use super::*;
#[test]
fn token_input_shows_dots_and_supports_editing_without_showing_the_secret() {
    let mut app = App::new(Config::default());
    let key = |c| crossterm::event::KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
    app.key(key('L')).unwrap();
    for c in "secret".chars() {
        app.key(key(c)).unwrap();
    }
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    let mut rendered = |app: &App| {
        t.draw(|f| app.render(f)).unwrap();
        t.backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
    };
    let text = rendered(&app);
    assert!(text.contains("••••••") && text.contains("6 characters"));
    assert!(!text.contains("secret"));
    app.key(crossterm::event::KeyEvent::new(
        KeyCode::Backspace,
        KeyModifiers::NONE,
    ))
    .unwrap();
    assert!(rendered(&app).contains("5 characters"));
    app.key(crossterm::event::KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    ))
    .unwrap();
    let cleared = rendered(&app);
    assert!(cleared.contains("No token entered") && !cleared.contains("••"));
}
#[test]
fn screens_do_not_offer_removed_browser_setup() {
    let mut app = App::new(Config::default());
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(142, 39)).unwrap();
    for screen in Screen::MAIN {
        app.screen = screen;
        t.draw(|f| app.render(f)).unwrap();
        let text = t
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        for removed in ["Firefox", "Chromium", ":connect-browser", "add-on"] {
            assert!(
                !text.contains(removed),
                "screen {screen:?} advertises {removed}"
            );
        }
    }
}
#[test]
fn external_queue_reorder_requests_one_refresh_without_a_status_feedback_loop() {
    let mut app = App::new(Config::default());
    app.screen = Screen::Queue;
    let value = |revision| serde_json::json!({"playback":{},"queue_len":30,"current":0,"repeat":"off","shuffle":false,"profile":"balanced","pid":1,"browser_pid":null,"backend":"test","playback_available":false,"browser_shared":false,"uptime_secs":0,"cache_entries":0,"message":"","sleep_remaining":null,"queue_revision":revision});
    app.on_status(serde_json::from_value(value(0)).unwrap());
    let changed: Status = serde_json::from_value(value(1)).unwrap();
    assert!(
        matches!(
            app.on_status(changed.clone()),
            Some(Request::QueuePage { offset: 0, .. })
        ),
        "same-length external reorders must refresh visible items"
    );
    assert!(
        app.on_status(changed).is_none(),
        "the refresh status response must not trigger another refresh"
    );
    app.queue_offset = 25;
    let mut shrunk = value(2);
    shrunk["queue_len"] = 3.into();
    assert!(
        matches!(
            app.on_status(serde_json::from_value(shrunk).unwrap()),
            Some(Request::QueuePage { offset: 0, .. })
        ),
        "removing the current page must return to a valid queue page"
    );
}
#[test]
fn first_manual_lyric_scroll_moves_the_visible_text() {
    let mut app = App::new(Config::default());
    app.screen = Screen::Queue;
    app.viewport = Size::new(142, 39);
    app.accept(
        &Request::QueuePage {
            offset: 0,
            annotated: true,
        },
        serde_json::json!({"items":[{"id":"fixture","title":"Our song","artist":"Our artist"}]}),
    )
    .unwrap();
    app.key(crossterm::event::KeyEvent::new(
        KeyCode::Char('l'),
        KeyModifiers::NONE,
    ))
    .unwrap();
    let text = (0..80)
        .map(|i| format!("Preview line {i:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    let lyrics = lyrics::Lyrics::parse(Some(&text), None, false).unwrap();
    app.accept_lyrics(LyricsResult {
        request: app.lyrics_request().unwrap(),
        state: lyrics::LyricsState::Found(std::sync::Arc::new(lyrics)),
    });
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(142, 39)).unwrap();
    t.draw(|f| app.render(f)).unwrap();
    let before: String = t
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(before.contains("Preview line 00"));
    app.key(crossterm::event::KeyEvent::new(
        KeyCode::Char('j'),
        KeyModifiers::NONE,
    ))
    .unwrap();
    t.draw(|f| app.render(f)).unwrap();
    let after: String = t
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(
        !after.contains("Preview line 00"),
        "the first j should move the top lyric row"
    );
    app.key(crossterm::event::KeyEvent::new(
        KeyCode::Char('k'),
        KeyModifiers::NONE,
    ))
    .unwrap();
    t.draw(|f| app.render(f)).unwrap();
    let back: String = t
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(back.contains("Preview line 00"));
    for _ in 0..80 {
        app.key(crossterm::event::KeyEvent::new(
            KeyCode::Char('j'),
            KeyModifiers::NONE,
        ))
        .unwrap();
    }
    app.viewport = Size::new(142, 48);
    t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(142, 48)).unwrap();
    t.draw(|f| app.render(f)).unwrap();
    let bottom = t.backend().buffer().clone();
    app.key(crossterm::event::KeyEvent::new(
        KeyCode::Char('k'),
        KeyModifiers::NONE,
    ))
    .unwrap();
    t.draw(|f| app.render(f)).unwrap();
    assert!(
        &bottom != t.backend().buffer(),
        "the first k after increasing viewport height must move visible lyrics"
    );
}
#[test]
fn selected_queue_song_can_open_lyrics_without_a_playback_backend() {
    let mut app = App::new(Config::default());
    app.screen = Screen::Queue;
    app.accept(&Request::QueuePage{offset:0,annotated:true},serde_json::json!({"items":[{"id":"saved-song","title":"Our saved song","artist":"Our artist","duration_ms":100000}]})).unwrap();
    let result = app
        .key(crossterm::event::KeyEvent::new(
            KeyCode::Char('l'),
            KeyModifiers::NONE,
        ))
        .unwrap();
    assert!(result.1.is_none());
    assert_eq!(app.screen, Screen::Lyrics);
    assert_eq!(app.lyrics_request().unwrap().query.title, "Our saved song");
    assert!(app.status.is_none());
}
#[test]
fn long_lyric_lines_can_be_scrolled_to_their_end() {
    let mut app = App::new(Config::default());
    app.screen = Screen::Lyrics;
    app.status=Some(serde_json::from_value(serde_json::json!({"playback":{"track":{"id":"sample","title":"Our song","artist":"Our artist"}},"queue_len":1,"current":0,"repeat":"off","shuffle":false,"profile":"balanced","pid":1,"browser_pid":null,"backend":"test","playback_available":false,"browser_shared":false,"uptime_secs":0,"cache_entries":0,"message":"","sleep_remaining":null})).unwrap());
    let text = format!("{} FINALWORDS", "Our long sample line ".repeat(40));
    let lyrics = lyrics::Lyrics::parse(Some(&text), None, false).unwrap();
    app.accept_lyrics(LyricsResult {
        request: app.lyrics_request().unwrap(),
        state: lyrics::LyricsState::Found(std::sync::Arc::new(lyrics)),
    });
    app.viewport = Size::new(40, 24);
    for _ in 0..100 {
        app.key(crossterm::event::KeyEvent::new(
            KeyCode::Char('j'),
            KeyModifiers::NONE,
        ))
        .unwrap();
    }
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 24)).unwrap();
    t.draw(|f| app.render(f)).unwrap();
    let all: String = t
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(all.contains("FINALWORDS"));
}
#[test]
fn token_entry_is_hidden_and_submits_only_to_local_storage() {
    let mut app = App::new(Config::default());
    let key = |c| crossterm::event::KeyEvent::new(c, KeyModifiers::NONE);
    assert!(app.key(key(KeyCode::Char('L'))).unwrap().1.is_none());
    assert!(app.token_input.is_some());
    for c in "artificial-secret-test".chars() {
        assert!(app.key(key(KeyCode::Char(c))).unwrap().1.is_none());
    }
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    t.draw(|f| app.render(f)).unwrap();
    let all: String = t
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(!all.contains("artificial-secret-test"));
    assert!(app.text.is_empty());
    assert!(app.key(key(KeyCode::Enter)).unwrap().1.is_none());
    assert!(app.token_input.is_none());
    assert!(matches!(app.auth_job, Some(LocalAuth::Save(_))));
}

#[tokio::test]
#[ignore = "visual QA export with public artwork and explicitly synthetic lyrics; no audio"]
async fn export_player_layout_for_visual_review() {
    let mut app = App::new(Config::default());
    app.screen = Screen::NowPlaying;
    let track=Track{id:"1445734224".into(),kind:"songs".into(),title:"Simple Man".into(),artist:"Lynyrd Skynyrd".into(),album:"Pronounced Leh-Nerd Skin-Nerd (Bonus Tracks)".into(),duration_ms:357933,url:None,artwork:Some("https://is1-ssl.mzstatic.com/image/thumb/Music115/v4/1e/5c/85/1e5c85bb-2b43-3057-da09-39446321a191/06UMGIM14960.rgb.jpg/{w}x{h}bb.jpg".into()),..Track::default()};
    app.status=Some(serde_json::from_value(serde_json::json!({"playback":{"track":track,"position":262.0,"duration":357.933,"volume":0.7},"queue_len":1,"current":0,"repeat":"off","shuffle":false,"profile":"balanced","pid":1,"browser_pid":null,"backend":"layout preview","playback_available":false,"browser_shared":false,"uptime_secs":0,"cache_entries":0,"message":"","sleep_remaining":null})).unwrap());
    app.note = "LAYOUT PREVIEW · no audio · synthetic text · real public album artwork".into();
    let (jobs, mut results, worker) = artwork::worker();
    jobs.send(app.artwork_request(Size::new(142, 39))).unwrap();
    let cover = tokio::time::timeout(std::time::Duration::from_secs(10), results.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(cover.image.is_some());
    app.accept_artwork(cover);
    worker.abort();
    let text = (0..28)
        .map(|i| {
            format!(
                "[{:02}:{:02}.00]{}",
                (210 + i * 3) / 60,
                (210 + i * 3) % 60,
                [
                    "A line of sample text for this layout",
                    "Centered words beside the album cover",
                    "The current verse follows the song clock",
                    "Use j and k to read at your own pace"
                ][i % 4]
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let lyrics = lyrics::Lyrics::parse(None, Some(&text), false).unwrap();
    app.accept_lyrics(LyricsResult {
        request: app.lyrics_request().unwrap(),
        state: lyrics::LyricsState::Found(std::sync::Arc::new(lyrics)),
    });
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(142, 39)).unwrap();
    t.draw(|f| app.render(f)).unwrap();
    let color = |c: Color, default| match c {
        Color::Rgb(r, g, b) => [r, g, b],
        _ => default,
    };
    let cells:Vec<_>=t.backend().buffer().content.iter().map(|c|serde_json::json!({"text":c.symbol(),"fg":color(c.fg,[255,255,255]),"bg":color(c.bg,[0,0,0]),"bold":c.modifier.contains(ratatui::style::Modifier::BOLD)})).collect();
    std::fs::write(
        "/tmp/rustune-player-preview.json",
        serde_json::to_vec(&serde_json::json!({"width":142,"height":39,"cells":cells})).unwrap(),
    )
    .unwrap();
}
