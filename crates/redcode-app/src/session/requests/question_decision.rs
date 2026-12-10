//! 1:1 port of `packages/app/src/session/requests/question-decision.ts`.

use crate::schema::form::{Answer, StringField, Value};
use anyhow::{Result, bail};
use std::future::Future;

#[derive(Clone, Debug, PartialEq)]
pub struct QuestionDecisionSelection {
    pub field: StringField,
    pub index: usize,
    pub option_id: String,
}

pub struct ReplyToQuestionDecisionsInput<F, Fut>
where
    F: FnOnce(Answer) -> Fut,
    Fut: Future<Output = Result<()>>,
{
    pub form_id: String,
    pub fields: Vec<QuestionDecisionSelection>,
    pub answer: Answer,
    pub submit_label: String,
    pub error_label: String,
    pub deliver: F,
}

/// Validates and delivers selected options directly through the DS decision contract without A2UI.
pub async fn reply_to_question_decisions<F, Fut>(
    input: ReplyToQuestionDecisionsInput<F, Fut>,
) -> Result<()>
where
    F: FnOnce(Answer) -> Fut,
    Fut: Future<Output = Result<()>>,
{
    let mut answer = input.answer;
    for selection in &input.fields {
        let _interaction_id = format!("{}_{}", input.form_id, selection.index);
        let _question = selection
            .field
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                selection
                    .field
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or(&input.submit_label);

        let valid = selection
            .field
            .options
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .any(|opt| opt.value == selection.option_id);

        if !valid {
            bail!("{}", input.error_label);
        }

        answer.insert(
            selection.field.key.clone(),
            Value::String(selection.option_id.clone()),
        );
    }

    (input.deliver)(answer).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::form::OptionItem;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    fn workers_field() -> StringField {
        StringField {
            key: "q0".into(),
            title: Some("Workers".into()),
            description: Some("How should worker jobs be scheduled?".into()),
            options: Some(vec![
                OptionItem {
                    value: "slot-queue".into(),
                    label: "Slot queue".into(),
                    description: None,
                },
                OptionItem {
                    value: "single-batch".into(),
                    label: "Single batch".into(),
                    description: None,
                },
            ]),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn validates_and_delivers_selected_options_directly_through_ds_decision_interaction() {
        let delivered = Arc::new(Mutex::new(Vec::<Answer>::new()));
        let delivered_ref = delivered.clone();

        reply_to_question_decisions(ReplyToQuestionDecisionsInput {
            form_id: "frm_decision".into(),
            fields: vec![QuestionDecisionSelection {
                index: 0,
                option_id: "slot-queue".into(),
                field: workers_field(),
            }],
            answer: BTreeMap::from([("q0".into(), Value::String("slot-queue".into()))]),
            submit_label: "Submit".into(),
            error_label: "Request failed".into(),
            deliver: move |value| {
                let delivered_ref = delivered_ref.clone();
                async move {
                    delivered_ref.lock().unwrap().push(value);
                    Ok(())
                }
            },
        })
        .await
        .unwrap();

        assert_eq!(
            *delivered.lock().unwrap(),
            vec![BTreeMap::from([(
                "q0".to_string(),
                Value::String("slot-queue".to_string())
            )])]
        );
    }

    #[tokio::test]
    async fn rejects_an_option_that_is_not_part_of_the_decision_contract() {
        let err = reply_to_question_decisions(ReplyToQuestionDecisionsInput {
            form_id: "frm_decision".into(),
            fields: vec![QuestionDecisionSelection {
                index: 0,
                option_id: "unknown-choice".into(),
                field: workers_field(),
            }],
            answer: BTreeMap::from([("q0".into(), Value::String("unknown-choice".into()))]),
            submit_label: "Submit".into(),
            error_label: "Request failed".into(),
            deliver: |_| async { Ok(()) },
        })
        .await
        .unwrap_err();

        assert_eq!(err.to_string(), "Request failed");
    }
}
