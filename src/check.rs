use crate::record::{Kind, Memory, field};
use crate::{Result, Server, store};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Description {
    subject: String,
    text: String,
}

fn judgment(m: &Memory, result: Option<&Value>) -> Option<Value> {
    let n = &m.note;
    let decision = result
        .and_then(|r| r["checks"].as_array())
        .and_then(|rows| rows.iter().find(|r| r["id"] == m.id));
    let (status, why) = match decision {
        Some(row) if row["status"] == "irrelevant" => return None,
        Some(row) => match (row["status"].as_str(), row["why"].as_str()) {
            (Some(s @ ("kept" | "broken" | "unsure")), Some(w)) if !w.trim().is_empty() => {
                (s, w.trim())
            }
            _ => ("unsure", "Invalid decision; review the evidence manually."),
        },
        None => ("unsure", "No verified decision for this rule."),
    };
    Some(
        json!({"id":m.id,"rule":n.text,"source":n.source,"words":n.source.quote,
        "date":n.source.when,"verdict":n.verdict,"status":status,"why":why}),
    )
}

impl Server {
    pub(crate) fn check(&self, input: &Description) -> Result<Value> {
        field(&input.subject, 128)?;
        field(&input.text, 4000)?;
        let mut matched = Vec::new();
        store::visit(&self.db, |m| {
            if m.note.kind != Kind::Fact
                && (m.note.subject == input.subject || m.note.subject == "*")
            {
                matched.push(m);
            }
        })?;
        let mut checks = Vec::new();
        let mut calls = Vec::new();
        let mut picker = if matched.is_empty() {
            "not_needed"
        } else {
            "ok"
        };
        for chunk in matched.chunks(20) {
            let rules = chunk
                .iter()
                .map(|m| json!({"id":m.id,"text":m.note.text,"verdict":m.note.verdict}))
                .collect::<Vec<_>>();
            let request =
                json!({"task":"check","subject":input.subject,"text":input.text,"rules":rules});
            let decision = self.picker.pick(&request);
            if let Some(meter) = decision.as_ref().and_then(|r| r.get("meter")) {
                calls.push(meter.clone());
            }
            if decision.as_ref().is_none_or(|r| !r["checks"].is_array()) {
                picker = self.picker.fallback();
            }
            checks.extend(chunk.iter().filter_map(|m| judgment(m, decision.as_ref())));
        }
        Ok(json!({"checks":checks,"picker":picker,"calls":calls}))
    }
}
