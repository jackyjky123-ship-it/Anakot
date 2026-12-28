//! Live manifest diffing for incremental AI scene-by-scene timeline streaming
//! and Follow-AI auto-jump preview.

use anakot_core::{Clip, ProjectManifest};
use std::collections::HashMap;

/// Delta between two consecutive [`ProjectManifest`] snapshots.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneDiff {
    pub added_clip_ids: Vec<String>,
    pub updated_clip_ids: Vec<String>,
    pub removed_clip_ids: Vec<String>,
    /// Start timestamp (seconds) of the most relevant newly landed or modified scene.
    pub latest_scene_time: Option<f64>,
    /// Human-readable label of the most relevant newly landed or modified scene.
    pub latest_scene_label: Option<String>,
}

impl SceneDiff {
    pub fn is_empty(&self) -> bool {
        self.added_clip_ids.is_empty()
            && self.updated_clip_ids.is_empty()
            && self.removed_clip_ids.is_empty()
    }
}

/// Compare `prev` and `next` manifests to determine added, updated, and removed
/// clips plus the target jump time/label for Follow-AI preview.
pub fn diff_manifests(prev: &ProjectManifest, next: &ProjectManifest) -> SceneDiff {
    let prev_map: HashMap<&str, &Clip> = prev.clips.iter().map(|c| (c.id.as_str(), c)).collect();
    let next_map: HashMap<&str, &Clip> = next.clips.iter().map(|c| (c.id.as_str(), c)).collect();

    let mut added: Vec<&Clip> = Vec::new();
    let mut updated: Vec<&Clip> = Vec::new();
    let mut removed_clip_ids: Vec<String> = Vec::new();

    for clip in &next.clips {
        match prev_map.get(clip.id.as_str()) {
            None => added.push(clip),
            Some(old) if *old != clip => updated.push(clip),
            Some(_) => {}
        }
    }

    for clip in &prev.clips {
        if !next_map.contains_key(clip.id.as_str()) {
            removed_clip_ids.push(clip.id.clone());
        }
    }

    // Pick the most prominent newly added clip (preferring latest timelineStart),
    // falling back to the most prominent updated clip.
    fn pick_latest<'a>(clips: &[&'a Clip]) -> Option<&'a Clip> {
        clips.iter().copied().max_by(|a, b| {
            a.timeline_start
                .total_cmp(&b.timeline_start)
                .then_with(|| a.id.cmp(&b.id))
        })
    }

    let focus_clip = pick_latest(&added).or_else(|| pick_latest(&updated));
    let (latest_scene_time, latest_scene_label) = match focus_clip {
        Some(clip) => (Some(clip.timeline_start), Some(clip.name.clone())),
        None => (None, None),
    };

    SceneDiff {
        added_clip_ids: added.into_iter().map(|c| c.id.clone()).collect(),
        updated_clip_ids: updated.into_iter().map(|c| c.id.clone()).collect(),
        removed_clip_ids,
        latest_scene_time,
        latest_scene_label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::{create_demo_project, TrackKind};

    #[test]
    fn diff_manifests_identifies_added_updated_removed_and_latest_scene() {
        let prev = create_demo_project().manifest;
        let mut next = prev.clone();

        // Remove one clip, update one clip, add two new scenes.
        next.clips.retain(|c| c.id != "clip-music-1");
        next.clips
            .iter_mut()
            .find(|c| c.id == "clip-scene-1")
            .unwrap()
            .duration = 5.0;
        next.clips.push(Clip::new(
            "clip-scene-3",
            "track-v2",
            TrackKind::Video,
            "Scene 3 · Metrics",
            8.5,
            3.5,
        ));
        next.clips.push(Clip::new(
            "clip-scene-4",
            "track-v2",
            TrackKind::Video,
            "Scene 4 · CTA",
            12.0,
            3.0,
        ));

        let diff = diff_manifests(&prev, &next);
        assert_eq!(diff.added_clip_ids, vec!["clip-scene-3", "clip-scene-4"]);
        assert_eq!(diff.updated_clip_ids, vec!["clip-scene-1"]);
        assert_eq!(diff.removed_clip_ids, vec!["clip-music-1"]);
        assert_eq!(diff.latest_scene_time, Some(12.0));
        assert_eq!(diff.latest_scene_label.as_deref(), Some("Scene 4 · CTA"));
    }

    #[test]
    fn diff_manifests_is_empty_for_identical_manifests() {
        let m = create_demo_project().manifest;
        let diff = diff_manifests(&m, &m);
        assert!(diff.is_empty());
        assert_eq!(diff.latest_scene_time, None);
    }
}
