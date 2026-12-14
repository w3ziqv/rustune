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
        let wanted = items.iter().map(|entry| entry.entry_id).collect();
        let ranks = queue.upcoming_ranks_for(&wanted);
        page["upcoming_ranks"] = Value::Object(
            items
                .iter()
                .map(|entry| {
                    (
                        entry.entry_id.to_string(),
                        json!(ranks.get(&entry.entry_id)),
                    )
                })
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
}
