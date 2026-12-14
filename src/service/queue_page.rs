//! Read-only projection of the service queue. Older clients need all upcoming
//! IDs. Annotated pages only carry ranks for the visible entry IDs.
use crate::queue::Queue;
use serde_json::{Value, json};

pub(super) fn queue_page(queue: &Queue, offset: usize, size: usize, annotated: bool) -> Value {
    let start = offset.min(queue.tracks.len());
    let end = start.saturating_add(size).min(queue.tracks.len());
    let items = &queue.tracks[start..end];
    let mut page = json!({
        "items": items, "offset": offset, "total": queue.tracks.len(),
        "revision": queue.revision
    });
    if annotated {
        page["upcoming_ranks"] = Value::Object(
            items
                .iter()
                .zip(queue.page_ranks(start..end))
                .map(|(entry, rank)| (entry.entry_id.to_string(), json!(rank)))
                .collect(),
        );
    } else {
        page["upcoming"] = json!(queue.upcoming_ids());
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Track, queue::Queue};
    use serde_json::json;

    #[test]
    fn page_uses_global_ranks_even_when_duplicate_songs_span_pages() {
        let mut queue = Queue::default();
        for _ in 0..4 {
            queue
                .push(Track {
                    id: "42".into(),
                    kind: "songs".into(),
                    ..Default::default()
                })
                .unwrap();
        }
        queue.current = Some(0);
        let page = queue_page(&queue, 2, 1, true);
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        assert_eq!(page["items"][0]["entry_id"], 3);
        assert_eq!(page["upcoming_ranks"], json!({"3":2}));
        assert_eq!(page["revision"], queue.revision);
        let past_end = queue_page(&queue, usize::MAX, 25, true);
        assert_eq!(past_end["items"], json!([]));
        assert_eq!(past_end["upcoming_ranks"], json!({}));
        assert_eq!(past_end["total"], 4);
    }

    fn assert_page_order(queue: &Queue, offset: usize) {
        let expected = queue.upcoming_ids();
        let page = queue_page(queue, offset, 25, true);
        let mut ids = std::collections::HashSet::new();
        assert!(queue.tracks.iter().all(|e| ids.insert(e.entry_id)));
        assert!(queue.current.is_none_or(|i| i < queue.tracks.len()));
        for item in queue.tracks.iter().skip(offset).take(25) {
            let rank = expected
                .iter()
                .position(|&id| id == item.entry_id)
                .map(|i| i + 1);
            assert_eq!(
                page["upcoming_ranks"][item.entry_id.to_string()],
                json!(rank)
            );
        }
    }

    #[test]
    fn page_ranks_match_traversal_across_mixed_edits() {
        use crate::model::Repeat;
        let mut rng = fastrand::Rng::with_seed(903);
        let mut queue = Queue::default();
        for _ in 0..60 {
            queue.push(Track::default()).unwrap();
        }
        for _ in 0..600 {
            let len = queue.tracks.len();
            let index = rng.usize(0..len);
            match rng.u8(0..10) {
                0 => {
                    queue.select(index);
                }
                1 => {
                    queue.advance(true);
                }
                2 => {
                    queue.previous();
                }
                3 => queue.set_shuffle(!queue.shuffle),
                4 => {
                    queue.repeat = *rng
                        .choice(&[Repeat::Off, Repeat::One, Repeat::All])
                        .unwrap()
                }
                5 if len > 1 => {
                    queue.remove(index);
                }
                6 => {
                    queue.move_item(index, rng.usize(0..len));
                }
                7 => queue
                    .insert_next(vec![Track::default()], Default::default())
                    .unwrap(),
                _ => queue.push(Track::default()).unwrap(),
            }
            assert_page_order(&queue, rng.usize(0..=queue.tracks.len()));
        }
    }

    #[test]
    #[ignore = "manual timing, use --nocapture on a quiet machine"]
    fn measure_large_queue_pages() {
        let mut queue = Queue::default();
        queue
            .append(vec![Track::default(); 10_000], Default::default())
            .unwrap();
        let measure = |label: &str, q: &Queue| {
            assert_page_order(q, 4_000);
            let start = std::time::Instant::now();
            for offset in (0..10_000).step_by(250) {
                std::hint::black_box(queue_page(q, offset, 25, true));
            }
            println!("{label}, 40 pages: {:?}", start.elapsed());
        };
        measure("duplicates", &queue);
        queue.set_shuffle(true);
        for i in 0..9_000 {
            queue.select(i);
        }
        measure("shuffle and history", &queue);
        for _ in 0..1_000 {
            queue.previous();
        }
        measure("forward history", &queue);
        for i in 0..100 {
            queue.move_item(i, 9000 - i);
        }
        measure("after 100 edits", &queue);
    }
}
