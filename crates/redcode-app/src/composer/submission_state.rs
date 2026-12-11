//! 1:1 port of `packages/app/src/composer/submission-state.ts`.

use crate::composer::schema::{ContextEntry, Prompt};

pub use crate::composer::submit::{
    ComposerSubmissionHandle, RestoredSubmission, create_memory_composer_state,
};

/// Mutable composer draft target captured for a submission lifecycle.
pub type ComposerStateTarget = crate::composer::submit::ComposerStateTarget;

/// Options controlling retargeting behavior when promoting a draft composer into a session composer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RetargetOptions {
    pub preserve_draft: bool,
}

/// Input parameters for creating a composer submission tracker.
pub struct ComposerSubmissionInput {
    pub target: ComposerStateTarget,
    pub prompt: Prompt,
    pub context: Vec<ContextEntry>,
}

/// Creates a submission state handle that tracks clearing, retargeting, and failure restoration.
pub fn create_composer_submission(
    target: ComposerStateTarget,
    prompt: Prompt,
    context: Vec<ContextEntry>,
) -> ComposerSubmissionHandle {
    crate::composer::submit::create_composer_submission(target, prompt, context)
}

/// Convenience constructor accepting a `ComposerSubmissionInput` struct matching the TypeScript call shape.
pub fn create_composer_submission_from_input(
    input: ComposerSubmissionInput,
) -> ComposerSubmissionHandle {
    create_composer_submission(input.target, input.prompt, input.context)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{
        ContentPart, FileContextItem, ImageAttachmentPart, ImageBlob, TextPart,
    };

    fn text_part(content: &str, start: f64, end: f64) -> ContentPart {
        ContentPart::Text(TextPart {
            content: content.to_owned(),
            start,
            end,
        })
    }

    fn file_context_entry(path: &str) -> ContextEntry {
        ContextEntry::File {
            item: FileContextItem {
                path: path.to_owned(),
                selection: None,
                comment: None,
                comment_id: None,
                comment_origin: None,
                preview: None,
                name: None,
                description: None,
            },
            key: format!("file:{path}:undefined:undefined"),
        }
    }

    #[test]
    fn keeps_failed_submission_restoration_with_the_prompt_where_it_started() {
        let target = create_memory_composer_state(None);
        let prompt = vec![text_part("prompt-A", 0.0, 8.0)];
        let context = vec![file_context_entry("src/index.ts")];

        let submission =
            create_composer_submission(target.clone(), prompt.clone(), context.clone());

        let restored = submission.restore().expect("expected restoration");
        assert!(restored.target.ptr_eq(&target));
        assert_eq!(restored.prompt, prompt);
        assert_eq!(restored.context, context);
        assert!(submission.current(&target));
    }

    #[test]
    fn moves_first_submit_restoration_and_context_to_the_promoted_session() {
        let draft = create_memory_composer_state(None);
        let session = create_memory_composer_state(None);
        let prompt = vec![text_part("first prompt", 0.0, 12.0)];
        let context = vec![file_context_entry("src/index.ts")];

        let submission =
            create_composer_submission(draft.clone(), prompt.clone(), context.clone());

        submission.retarget(session.clone(), false);

        let restored = submission.restore().expect("expected restoration");
        assert!(restored.target.ptr_eq(&session));
        assert_eq!(restored.prompt, prompt);
        assert_eq!(restored.context, context);
        assert!(submission.current(&session));
        assert!(!submission.current(&draft));

        let session_items = session.context_items();
        assert_eq!(session_items.len(), 1);
        assert!(matches!(
            &session_items[0],
            ContextEntry::File { item, .. } if item.path == "src/index.ts"
        ));
    }

    #[test]
    fn clears_the_original_first_submit_prompt_after_retargeting() {
        let workspace = create_memory_composer_state(None);
        let session = create_memory_composer_state(None);
        workspace.set(vec![text_part("first prompt", 0.0, 12.0)], None);

        let submission =
            create_composer_submission(workspace.clone(), workspace.current(), Vec::new());

        submission.retarget(session.clone(), false);
        submission.clear();

        assert!(matches!(
            &workspace.current()[0],
            ContentPart::Text(part) if part.content.is_empty()
        ));
        assert!(matches!(
            &session.current()[0],
            ContentPart::Text(part) if part.content.is_empty()
        ));
    }

    #[test]
    fn does_not_restore_over_a_prompt_edited_after_submission() {
        let target = create_memory_composer_state(None);
        target.set(vec![text_part("submitted", 0.0, 9.0)], None);

        let submission = create_composer_submission(target.clone(), target.current(), Vec::new());

        submission.clear();
        target.set(vec![text_part("new draft", 0.0, 9.0)], None);

        assert!(submission.restore().is_none());
        assert!(matches!(
            &target.current()[0],
            ContentPart::Text(part) if part.content == "new draft"
        ));
    }

    #[test]
    fn preserves_a_prepared_follow_up_and_recovers_both_inputs_when_the_first_send_fails() {
        let draft = create_memory_composer_state(Some("first prompt"));
        let session = create_memory_composer_state(Some("follow-up"));

        let submission = create_composer_submission(draft.clone(), draft.current(), Vec::new());
        submission.retarget(session.clone(), true);
        submission.clear();

        assert!(matches!(
            &draft.current()[0],
            ContentPart::Text(part) if part.content.is_empty()
        ));
        assert!(matches!(
            &session.current()[0],
            ContentPart::Text(part) if part.content == "follow-up"
        ));
        assert_eq!(
            submission.restore().map(|r| r.prompt),
            Some(vec![
                text_part("first prompt", 0.0, 12.0),
                text_part("\n\n", 12.0, 14.0),
                text_part("follow-up", 14.0, 23.0),
            ])
        );

        session.set(vec![text_part("edited", 0.0, 6.0)], None);
        assert!(submission.restore().is_none());
    }

    #[test]
    fn preserves_attachment_only_follow_up_when_retargeting_with_preserve_draft() {
        let draft = create_memory_composer_state(Some("first"));
        let session = create_memory_composer_state(None);
        let attachment = ContentPart::Image(ImageAttachmentPart {
            id: "img-1".to_owned(),
            filename: "shot.png".to_owned(),
            source_path: None,
            mime: "image/png".to_owned(),
            blob: ImageBlob {
                id: "blob-1".to_owned(),
                url: "blob:shot".to_owned(),
            },
        });
        session.set(vec![text_part("", 0.0, 0.0), attachment.clone()], None);

        let submission = create_composer_submission_from_input(ComposerSubmissionInput {
            target: draft.clone(),
            prompt: draft.current(),
            context: Vec::new(),
        });
        submission.retarget(session.clone(), RetargetOptions { preserve_draft: true }.preserve_draft);
        submission.clear();

        assert!(matches!(
            &draft.current()[0],
            ContentPart::Text(part) if part.content.is_empty()
        ));
        assert_eq!(session.current().len(), 2);

        let restored = submission.restore().expect("expected combined prompt");
        assert!(restored.appended_following);
        assert!(restored.prompt.contains(&attachment));
    }
}
