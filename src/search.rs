use crate::record::{Kind, Memory, field};
use crate::{Result, Server, store};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Search {
    query: String,
    need: String,
    kind: Option<Kind>,
    subject: Option<String>,
}

struct Hit {
    memory: Memory,
    score: f32,
    cosine: Option<f32>,
}

fn grams(s: &str) -> HashSet<(char, char)> {
    let mut result = HashSet::new();
    for word in s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let mut prev = '\0';
        for c in word.chars() {
            result.insert((prev, c));
            prev = c;
        }
    }
    result
}

fn count(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

fn similarity(query: &[f32], vector: &[u8]) -> Option<f32> {
    if vector.len() != query.len().checked_mul(4)? {
        return None;
    }
    let mut score = 0.0;
    for (x, b) in query.iter().zip(vector.as_chunks::<4>().0) {
        let y = f32::from_le_bytes(*b);
        score = x.mul_add(y, score);
    }
    score.is_finite().then_some(score.clamp(-1.0, 1.0))
}

impl Search {
    fn supported(&self, hit: &Hit) -> bool {
        if hit.cosine.is_some() {
            return hit.score >= 0.58;
        }
        let literal = self.query.to_lowercase();
        let mut terms = grams(&literal);
        if let Some(subject) = &self.subject {
            let topic = subject.to_lowercase();
            if literal.contains(&topic) {
                let shared = grams(&topic);
                terms.retain(|term| !shared.contains(term));
            }
        }
        let body = grams(&hit.memory.note.text.to_lowercase());
        let matched = terms.intersection(&body).count();
        let fraction = count(matched) / count(terms.len()).max(1.0);
        fraction >= 0.55 || (matched >= 4 && fraction >= 0.20)
    }

    fn candidates(&self, server: &Server) -> Result<Vec<Hit>> {
        field(&self.query, 2000)?;
        field(&self.need, 1000)?;
        if let Some(subject) = &self.subject {
            field(subject, 128)?;
        }
        let v = server
            .embedder
            .embed(&format!("{} {}", self.query, self.need));
        let literal = self.query.to_lowercase();
        let words = grams(&literal);
        let mut top = Vec::with_capacity(21);
        store::visit(&server.db, |m| {
            if self.kind.is_some_and(|kind| kind != m.note.kind)
                || self.subject.as_ref().is_some_and(|s| s != &m.note.subject)
            {
                return;
            }
            let hay = m.note.text.to_lowercase();
            let overlap = if hay.contains(&literal) {
                1.0
            } else {
                let other = grams(&hay);
                count(words.intersection(&other).count()) / count(words.len()).max(1.0)
            };
            let cosine = v
                .as_deref()
                .zip(m.vector.as_deref())
                .and_then(|(q, b)| similarity(q, b));
            if cosine.is_none() && overlap <= 0.0 {
                return;
            }
            let score = cosine.map_or(overlap, |c| c.mul_add(0.82, 0.18 * overlap));
            let idx = top.partition_point(|h: &Hit| {
                h.score > score || (h.score.total_cmp(&score).is_eq() && h.memory.id > m.id)
            });
            if idx < 20 {
                top.insert(
                    idx,
                    Hit {
                        memory: m,
                        score,
                        cosine,
                    },
                );
                top.truncate(20);
            }
        })?;
        Ok(top)
    }
}

#[derive(Deserialize)]
struct Pick {
    id: Option<i64>,
    confidence: f32,
}

fn valid_pick(response: &Value, hits: &[Hit]) -> Option<Pick> {
    response.get("id")?;
    let pick: Pick = serde_json::from_value(response.clone()).ok()?;
    if !(0.0..=1.0).contains(&pick.confidence)
        || pick
            .id
            .is_some_and(|id| !hits.iter().any(|h| h.memory.id == id))
    {
        return None;
    }
    Some(pick)
}

impl Server {
    pub(crate) fn find(&self, query: &Search) -> Result<Value> {
        let hits = query.candidates(self)?;
        let Some(best) = hits.first() else {
            return Ok(
                json!({"memory":null,"confidence":1.0,"retrieval":"empty","picker":"not_needed","calls":[]}),
            );
        };
        let candidates = hits.iter().map(|h| {
            let n = &h.memory.note;
            json!({"id":h.memory.id,"subject":n.subject,"text":n.text,"kind":n.kind,"verdict":n.verdict})
        }).collect::<Vec<_>>();
        let mut request =
            json!({"task":"find","query":query.query,"need":query.need,"candidates":candidates});
        let mut calls = Vec::new();
        let mut vote = |request: &Value| {
            let mut response = self.picker.pick(request)?;
            let choice = valid_pick(&response, &hits);
            if let Some(meter) = response.get_mut("meter") {
                if meter["ticket"].is_number() {
                    meter["choice"] = json!(choice.as_ref().and_then(|c| c.id));
                }
                calls.push(meter.take());
            }
            choice
        };
        let mut decision = vote(&request);
        if self.consensus
            && let Some(first) = decision.as_mut()
            && first.id.is_some()
        {
            if let Some(rows) = request["candidates"].as_array_mut() {
                rows.reverse();
            }
            if let Some(second) = vote(&request) {
                if first.id == second.id {
                    first.confidence = first.confidence.min(second.confidence);
                } else {
                    first.id = None;
                    first.confidence = 0.5;
                }
            } else {
                decision = None;
            }
        }
        let gap = best.score - hits.get(1).map_or(0.0, |h| h.score);
        let (picker, id, confidence) = if let Some(choice) = decision {
            ("ok", choice.id, choice.confidence)
        } else {
            let keep = query.supported(best);
            let score = best.score.clamp(0.0, 1.0);
            (
                self.picker.fallback(),
                keep.then_some(best.memory.id),
                if keep { score } else { 1.0 - score },
            )
        };
        let selected = hits
            .iter()
            .find(|h| Some(h.memory.id) == id)
            .map(|h| &h.memory);
        let retrieval = if hits.iter().any(|h| h.cosine.is_some()) {
            "hybrid"
        } else {
            "words"
        };
        Ok(
            json!({"memory":selected,"confidence":confidence,"retrieval":retrieval,"picker":picker,
            "score":best.score,"gap":gap,"candidate_count":hits.len(),"calls":calls}),
        )
    }
}
