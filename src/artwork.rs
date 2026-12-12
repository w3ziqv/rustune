//! Bounded, lazy artwork loading. No credentials are sent to image hosts.
use crate::config::PerformanceMode;
use anyhow::{Result, ensure};
use image::{DynamicImage, ImageReader};
use ratatui::layout::Size;
use ratatui_image::{picker::ProtocolType, protocol::Protocol};
use std::{io::Cursor, sync::Arc, time::Duration};
use tokio::sync::{mpsc, watch};

const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const COVER_SIZE: Size = Size::new(24, 12);

pub fn artwork_url(template: &str, pixels: u32) -> Result<reqwest::Url> {
    ensure!(
        template.len() <= 4096 && (1..=512).contains(&pixels),
        "invalid artwork request"
    );
    let url = reqwest::Url::parse(
        &template
            .replace("{w}", &pixels.to_string())
            .replace("{h}", &pixels.to_string()),
    )?;
    ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port_or_known_default() == Some(443)
            && url.host_str().is_some_and(|h| h.ends_with(".mzstatic.com")),
        "unsupported artwork host"
    );
    Ok(url)
}

pub fn decode_cover(bytes: &[u8], pixels: u32) -> Result<DynamicImage> {
    ensure!(
        bytes.len() <= MAX_BYTES && (1..=512).contains(&pixels),
        "artwork exceeds limits"
    );
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader.decode()?.thumbnail(pixels, pixels))
}

async fn fetch(client: &reqwest::Client, template: &str, pixels: u32) -> Result<DynamicImage> {
    let mut response = client
        .get(artwork_url(template, pixels)?)
        .send()
        .await?
        .error_for_status()?;
    ensure!(
        response.content_length().unwrap_or(0) <= MAX_BYTES as u64,
        "artwork exceeds limits"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= MAX_BYTES,
            "artwork exceeds limits"
        );
        bytes.extend_from_slice(&chunk);
    }
    tokio::task::spawn_blocking(move || decode_cover(&bytes, pixels)).await?
}

#[derive(Clone, PartialEq, Eq)]
pub struct CoverRequest {
    pub size: Size,
    pub url: String,
    pub profile: PerformanceMode,
    pub protocol: ProtocolType,
    pub cell: (u16, u16),
    pub image_id: u32,
    pub background: [u8; 3],
}
pub struct CoverResult {
    pub request: CoverRequest,
    pub image: Option<Arc<Protocol>>,
}

pub(crate) fn fits_canvas(size: Size, (cw, ch): (u16, u16)) -> bool {
    (1..=64).contains(&cw)
        && (1..=128).contains(&ch)
        && u64::from(size.width) * u64::from(size.height) * u64::from(cw) * u64::from(ch)
            <= 2_000_000
}

fn encode(image: &DynamicImage, request: &CoverRequest) -> Result<Protocol> {
    ensure!(
        (1..=96).contains(&request.size.width) && (1..=48).contains(&request.size.height),
        "artwork cell area exceeds limit"
    );
    if request.protocol == ProtocolType::Halfblocks {
        let image = image.resize_exact(
            u32::from(request.size.width),
            u32::from(request.size.height) * 2,
            image::imageops::FilterType::Nearest,
        );
        return Ok(Protocol::Halfblocks(
            ratatui_image::protocol::halfblocks::Halfblocks::new(image, request.size)?,
        ));
    }
    ensure!(
        fits_canvas(request.size, request.cell),
        "invalid artwork geometry or pixel area"
    );
    let (cw, ch) = request.cell;
    let width = u32::from(request.size.width) * u32::from(cw);
    let height = u32::from(request.size.height) * u32::from(ch);
    let resized = image.resize(width, height, image::imageops::FilterType::Triangle);
    let [r, g, b] = request.background;
    let mut canvas = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        width,
        height,
        image::Rgba([r, g, b, 255]),
    ));
    image::imageops::overlay(
        &mut canvas,
        &resized,
        i64::from((width - resized.width()) / 2),
        i64::from((height - resized.height()) / 2),
    );
    match request.protocol {
        ProtocolType::Kitty => Ok(Protocol::Kitty(ratatui_image::protocol::kitty::Kitty::new(
            canvas,
            request.size,
            request.image_id,
            false,
            false,
        )?)),
        ProtocolType::Iterm2 => Ok(Protocol::ITerm2(
            ratatui_image::protocol::iterm2::Iterm2::new(canvas, request.size, false)?,
        )),
        _ => anyhow::bail!("unsupported artwork protocol"),
    }
}

/// One decode in flight, one pending request and one decoded source. Keeping
/// the latest request in a watch channel bounds work during resize bursts.
pub fn worker() -> (
    watch::Sender<Option<CoverRequest>>,
    mpsc::Receiver<CoverResult>,
    tokio::task::JoinHandle<()>,
) {
    let (requests, pending) = watch::channel(None);
    let (done, results) = mpsc::channel(1);
    let mut client = None;
    let task = tokio::spawn(run_worker(pending, done, async move |url: &str, pixels| {
        let client = match &mut client {
            Some(client) => client,
            slot @ None => slot.insert(
                reqwest::Client::builder()
                    .https_only(true)
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(5))
                    .build()?,
            ),
        };
        fetch(client, url, pixels).await
    }));
    (requests, results, task)
}

async fn run_worker(
    mut pending: watch::Receiver<Option<CoverRequest>>,
    done: mpsc::Sender<CoverResult>,
    mut load: impl AsyncFnMut(&str, u32) -> Result<DynamicImage>,
) {
    let mut source: Option<(String, u32, Arc<DynamicImage>)> = None;
    while pending.changed().await.is_ok() {
        let request = pending.borrow_and_update().clone();
        let Some(request) = request.filter(|r| r.profile.limits().artwork_entries > 0) else {
            source = None;
            continue;
        };
        let pixels = request.profile.limits().artwork_pixels;
        if !source
            .as_ref()
            .is_some_and(|(url, p, _)| url == &request.url && *p == pixels)
        {
            source = None;
            if let Ok(image) = load(&request.url, pixels).await {
                source = Some((request.url.clone(), pixels, Arc::new(image)));
            }
        }
        if pending.has_changed().unwrap_or(true) {
            continue;
        }
        let image = if let Some((_, _, decoded)) = &source {
            let decoded = Arc::clone(decoded);
            let options = request.clone();
            tokio::task::spawn_blocking(move || encode(&decoded, &options))
                .await
                .ok()
                .and_then(Result::ok)
                .map(Arc::new)
        } else {
            None
        };
        // A navigation/track change invalidates any result still in flight.
        if pending.has_changed().unwrap_or(true) {
            continue;
        }
        if done.send(CoverResult { request, image }).await.is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> CoverRequest {
        CoverRequest {
            size: Size::new(58, 29),
            url: "first".into(),
            profile: PerformanceMode::Balanced,
            protocol: ProtocolType::Halfblocks,
            cell: (10, 20),
            image_id: 1,
            background: [0, 0, 0],
        }
    }

    #[tokio::test]
    async fn changing_tracks_while_loading_only_encodes_the_latest_size() {
        let (jobs, pending) = watch::channel(None);
        let (done, mut results) = mpsc::channel(1);
        let (started, mut loads) = mpsc::channel(4);
        let (resume, mut gate) = mpsc::channel(1);
        let worker = tokio::spawn(run_worker(pending, done, async move |url: &str, _| {
            started.send(url.to_owned()).await.unwrap();
            if url == "first" {
                gate.recv().await.unwrap();
            }
            Ok(DynamicImage::new_rgb8(48, 48))
        }));
        let test = async {
            let mut r = request();
            jobs.send(Some(r.clone())).unwrap();
            assert_eq!(loads.recv().await.unwrap(), "first");
            r.url = "second".into();
            for w in [30, 42, 60] {
                r.size = Size::new(w, w / 2);
                jobs.send(Some(r.clone())).unwrap();
            }
            resume.send(()).await.unwrap();
            let latest = results.recv().await.unwrap();
            assert_eq!(latest.request.url, "second");
            assert_eq!(latest.image.unwrap().size(), r.size);
            assert_eq!(loads.recv().await.unwrap(), "second");
            r.size = Size::new(24, 12);
            jobs.send(Some(r.clone())).unwrap();
            assert_eq!(results.recv().await.unwrap().image.unwrap().size(), r.size);
            assert!(
                loads.try_recv().is_err(),
                "resize must reuse the decoded cover"
            );
        };
        tokio::time::timeout(Duration::from_secs(3), test)
            .await
            .unwrap();
        drop(jobs);
        worker.await.unwrap();
    }

    #[test]
    fn smooth_protocols_are_bounded_and_keep_the_requested_cell_area() {
        let mut r = request();
        let img = DynamicImage::new_rgb8(48, 48);
        r.size = Size::new(24, 12);
        for protocol in [ProtocolType::Kitty, ProtocolType::Iterm2] {
            r.protocol = protocol;
            assert_eq!(encode(&img, &r).unwrap().size(), r.size);
        }
        r.size = Size::new(96, 48);
        r.cell = (64, 128);
        assert!(encode(&img, &r).is_err());
    }

    #[test]
    fn cover_encoding_fills_the_requested_cell_area_even_for_small_source_images() {
        let request = request();
        let encoded = encode(&DynamicImage::new_rgb8(64, 64), &request).unwrap();
        assert_eq!(encoded.size(), Size::new(58, 29));
    }
}
