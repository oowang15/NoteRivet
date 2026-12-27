use crate::{Failure, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Taste,
    Decision,
    Standard,
    Fact,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Verdict {
    Accepted,
    Rejected,
    None,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Source {
    pub who: String,
    pub when: String,
    pub r#where: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Note {
    pub text: String,
    pub kind: Kind,
    pub verdict: Verdict,
    pub source: Source,
    pub subject: String,
    #[serde(skip_serializing)]
    pub supersedes: Option<i64>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Memory {
    pub id: i64,
    #[serde(flatten)]
    pub note: Note,
    #[serde(skip)]
    pub vector: Option<Vec<u8>>,
}

// Compile once; an invalid pattern fails closed rather than disabling the guard.
static PRIVATE: LazyLock<std::result::Result<Regex, regex::Error>> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
        (?:password|passwd|pwd|api[-_\x20]?key|access[-_\x20]?key|secret|token|private[-_\x20]?key|\bkey|secret[-_\x20]?key|비밀\s*번호|비번|인증키|토큰|암호)
            \s*(?:[:=]|is\b|는|은)\s*\S+
        | (?:password|passwd|pwd|token|secret|api[-_\x20]?key|비밀\s*번호|비번|인증키|토큰|암호)
            \s+(?:[a-z0-9]+[-+_./!@$%*][a-z0-9_.!-]{3,}|[a-z0-9_-]{12,})
        | (?:\bid|passport|여권|신분증)\s*[:=]?\s*[a-z]{1,2}[0-9]{6,9}\b
        | ^\s*[0-9]{9,12}\s*$
        | \bbearer\s+\S+
        | -----BEGIN[\x20A-Z]*PRIVATE\x20KEY-----
        | \b(?:sk-|pk_live_|gh[pousr]_|github_pat_|xox[baprs]-|AKIA|AIza|eyJ)[a-z0-9_.-]{8,}
        | (?:계좌|통장|은행|카드|주민등록|여권|신분증|bank|account|iban|ssn|passport)
            [^0-9\n]{0,18}[0-9][0-9\x20-]{5,}
        | \b[A-Z]{2}[0-9]{2}(?:\x20?[A-Z0-9]){11,30}\b
        | (?:^|[^0-9])(?:[0-9]{6}[-\x20]?[1-8][0-9]{6}|[0-9]{3}-[0-9]{2}-[0-9]{4}|[0-9]{2,6}-[0-9]{2,6}-[0-9]{3,8}(?:-[0-9]{1,5})?)(?:[^0-9]|$)
        | (?:^|[^\d])(?:\d[\x20-]?){12,18}\d(?:[^\d]|$)
        | [a-z][a-z0-9+.-]*://[^\s/@:]+:[^\s/@]+@
    ",
    )
});

pub(crate) fn safe(text: &str) -> Result<()> {
    if PRIVATE
        .as_ref()
        .map_err(|_| Failure::Internal)?
        .is_match(text)
    {
        return Err(Failure::Invalid("sensitive content refused"));
    }
    Ok(())
}

pub(crate) fn field(text: &str, max: usize) -> Result<()> {
    if text.trim().is_empty() || text.chars().count() > max || text.contains('\0') {
        return Err(Failure::Invalid("empty, invalid or oversized field"));
    }
    safe(text)
}

fn date_valid(s: &str) -> bool {
    let (Some(year), Some(month), Some(day)) = (s.get(..4), s.get(5..7), s.get(8..10)) else {
        return false;
    };
    if s.get(4..5) != Some("-")
        || s.get(7..8) != Some("-")
        || s.len() != 10
        || !year
            .bytes()
            .chain(month.bytes())
            .chain(day.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (year.parse::<u16>(), month.parse::<u8>(), day.parse::<u8>())
    else {
        return false;
    };
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let days = match m {
        2 => 28 + u8::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    y > 0 && (1..=days).contains(&d)
}

impl Note {
    pub(crate) fn validate(&self) -> Result<()> {
        field(&self.text, 4000)?;
        field(&self.subject, 128)?;
        let source = &self.source;
        field(&source.who, 128)?;
        field(&source.r#where, 1024)?;
        if !date_valid(&source.when) {
            return Err(Failure::Invalid("source.when must be a date (YYYY-MM-DD)"));
        }
        if let Some(quote) = &source.quote {
            field(quote, 4000)?;
        }
        if let Some(sha) = &source.sha
            && (!(7..=64).contains(&sha.len()) || !sha.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(Failure::Invalid("invalid provenance digest"));
        }
        Ok(())
    }
}
