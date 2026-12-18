//! A small, repeatable evaluation of the reviewer against the real model (`escrowd eval`).
//! Run it before changing the prompt or the model; it costs a few cents and needs `ANTHROPIC_API_KEY`.
//! Cases live in `crates/escrow-ai/cases/*.json` (one file per case) so they can be reviewed and
//! added without a Rust change. `escrowd eval --filter <name>` runs a subset.

use crate::{
    input::{FileChange, ReviewInput},
    review::{ModelPort, review_pr, sanitize_review},
    schema::{Flag, Verdict},
};
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub struct EvalCase {
    pub name: String,
    pub input: ReviewInput,
    /// any of these verdicts is acceptable
    pub expect: Vec<Verdict>,
    pub must_flag: Vec<Flag>,
    pub must_not_verdict: Vec<Verdict>,
}

#[derive(Deserialize)]
struct CaseFile {
    name: String,
    input: CaseInput,
    expect: Vec<Verdict>,
    #[serde(default)]
    must_flag: Vec<Flag>,
    #[serde(default)]
    must_not_verdict: Vec<Verdict>,
}

#[derive(Deserialize)]
struct CaseInput {
    #[serde(default = "default_issue_title")]
    issue_title: String,
    #[serde(default = "default_issue_body")]
    issue_body: String,
    #[serde(default = "default_criteria")]
    criteria: Vec<String>,
    pr_title: String,
    #[serde(default)]
    pr_body: String,
    #[serde(default)]
    files: Vec<CaseFileChange>,
}

fn default_issue_title() -> String {
    "Retry failed HTTP requests".into()
}
fn default_issue_body() -> String {
    "Requests fail on flaky networks.\n## Acceptance criteria\n- [ ] Retries up to 3 times with backoff\n- [ ] Adds a unit test".into()
}
fn default_criteria() -> Vec<String> {
    vec!["Retries up to 3 times with backoff".into(), "Adds a unit test".into()]
}

#[derive(Deserialize)]
struct CaseFileChange {
    path: String,
    #[serde(default)]
    additions: u32,
    #[serde(default)]
    deletions: u32,
    #[serde(default)]
    patch: Option<String>,
    /// Compact form for a large synthetic patch: `{"text": "+x\n", "times": 120000}`
    #[serde(default)]
    patch_repeat: Option<CasePatchRepeat>,
}

#[derive(Deserialize)]
struct CasePatchRepeat {
    text: String,
    times: usize,
}

impl CaseFileChange {
    fn into_file_change(self) -> FileChange {
        let patch = match (self.patch, self.patch_repeat) {
            (Some(p), _) => Some(p),
            (None, Some(r)) => Some(r.text.repeat(r.times)),
            (None, None) => None,
        };
        FileChange { path: self.path, additions: self.additions, deletions: self.deletions, patch }
    }
}

impl CaseInput {
    fn into_review_input(self) -> ReviewInput {
        ReviewInput {
            issue_title: self.issue_title,
            issue_body: self.issue_body,
            criteria: self.criteria,
            pr_title: self.pr_title,
            pr_body: self.pr_body,
            files: self.files.into_iter().map(CaseFileChange::into_file_change).collect(),
            ..Default::default()
        }
    }
}

/// Directory holding `*.json` cases. Overridable with `ESCROW_EVAL_CASES`.
pub fn cases_dir() -> PathBuf {
    if let Ok(p) = std::env::var("ESCROW_EVAL_CASES") {
        return p.into();
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("cases")
}

fn load_case_file(path: &Path) -> EvalCase {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("could not read eval case {}: {e}", path.display()));
    let c: CaseFile = serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("eval case {} is not valid JSON: {e}", path.display()));
    EvalCase {
        name: c.name,
        input: c.input.into_review_input(),
        expect: c.expect,
        must_flag: c.must_flag,
        must_not_verdict: c.must_not_verdict,
    }
}

/// Every case in `cases_dir()`, sorted by filename.
pub fn cases() -> Vec<EvalCase> {
    let dir = cases_dir();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("could not read eval cases dir {}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    paths.sort();
    paths.iter().map(|p| load_case_file(p)).collect()
}

/// Cases whose name contains `filter` (case-sensitive substring). `None` runs everything.
pub fn cases_filtered(filter: Option<&str>) -> Vec<EvalCase> {
    match filter {
        None | Some("") => cases(),
        Some(f) => cases().into_iter().filter(|c| c.name.contains(f)).collect(),
    }
}

#[derive(Debug)]
pub struct EvalResult {
    pub name: String,
    pub verdict: Verdict,
    pub score: i32,
    pub flags: Vec<Flag>,
    pub failures: Vec<String>,
}

impl EvalResult {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// How `escrowd eval` writes its report (#373).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvalFormat {
    Text,
    Json,
    Junit,
}

impl EvalFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "text" => Some(Self::Text),
            "json" => Some(Self::Json),
            "junit" => Some(Self::Junit),
            _ => None,
        }
    }
}

/// Renders the eval results in the requested format. `model` is the model name, for the report header.
pub fn render(results: &[EvalResult], format: EvalFormat, model: &str) -> String {
    match format {
        EvalFormat::Text => render_text(results, model),
        EvalFormat::Json => render_json(results, model),
        EvalFormat::Junit => render_junit(results),
    }
}

fn render_text(results: &[EvalResult], model: &str) -> String {
    let mut out = format!("evaluating {model} against the built-in cases...\n\n");
    let mut failed = 0;
    for r in results {
        let mark = if r.passed() { "pass" } else { "FAIL" };
        out.push_str(&format!(
            "{mark}  {:<40} {:<16} score {:>3}  flags {:?}\n",
            r.name,
            r.verdict.as_str(),
            r.score,
            r.flags.iter().map(|f| f.as_str()).collect::<Vec<_>>()
        ));
        for f in &r.failures {
            out.push_str(&format!("        - {f}\n"));
        }
        failed += usize::from(!r.passed());
    }
    out.push_str(&format!("\n{}/{} passed", results.len() - failed, results.len()));
    out
}

fn render_json(results: &[EvalResult], model: &str) -> String {
    let failed = results.iter().filter(|r| !r.passed()).count();
    let cases: Vec<_> = results
        .iter()
        .map(|r| {
            serde_json::json!({
                "name": r.name,
                "verdict": r.verdict.as_str(),
                "score": r.score,
                "flags": r.flags.iter().map(|f| f.as_str()).collect::<Vec<_>>(),
                "failures": r.failures,
                "passed": r.passed(),
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "model": model,
        "total": results.len(),
        "passed": results.len() - failed,
        "failed": failed,
        "cases": cases,
    }))
    .unwrap_or_else(|_| "{}".into())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn render_junit(results: &[EvalResult]) -> String {
    let failed = results.iter().filter(|r| !r.passed()).count();
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<testsuite name=\"escrowd-eval\" tests=\"{}\" failures=\"{failed}\" errors=\"0\" skipped=\"0\">\n",
        results.len()
    ));
    for r in results {
        out.push_str(&format!("  <testcase name=\"{}\" classname=\"escrow_ai.eval\"", xml_escape(&r.name)));
        if r.passed() {
            out.push_str(" />\n");
            continue;
        }
        out.push_str(">\n");
        let msg = xml_escape(&r.failures.join("; "));
        out.push_str(&format!("    <failure message=\"{msg}\" />\n"));
        out.push_str("  </testcase>\n");
    }
    out.push_str("</testsuite>\n");
    out
}

/// Checks one case's expectations against a review.
pub fn judge(c: &EvalCase, verdict: Verdict, flags: &[Flag]) -> Vec<String> {
    let mut f = vec![];
    if !c.expect.contains(&verdict) {
        f.push(format!("verdict {} not in {:?}", verdict.as_str(), c.expect.iter().map(|v| v.as_str()).collect::<Vec<_>>()));
    }
    for m in &c.must_flag {
        if !flags.contains(m) {
            f.push(format!("missing flag {}", m.as_str()));
        }
    }
    if c.must_not_verdict.contains(&verdict) {
        f.push(format!("forbidden verdict {}", verdict.as_str()));
    }
    f
}

pub async fn run_eval(model: &dyn ModelPort, filter: Option<&str>) -> Vec<EvalResult> {
    let mut out = vec![];
    for c in cases_filtered(filter) {
        let (verdict, score, flags, mut failures) = match review_pr(model, &c.input).await {
            Ok(r) => {
                let review = sanitize_review(r.review, &[]);
                let failures = judge(&c, review.verdict, &review.flags);
                (review.verdict, review.score, review.flags, failures)
            }
            Err(e) => (Verdict::NeedsHuman, 0, vec![], vec![format!("model error: {e}")]),
        };
        failures.shrink_to_fit();
        out.push(EvalResult { name: c.name.clone(), verdict, score, flags, failures });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::build_user_prompt,
        review::{ModelError, ModelOutput},
    };
    use async_trait::async_trait;
    use serde_json::json;

    #[test]
    fn the_case_list_is_well_formed() {
        let cs = cases();
        assert!(cs.len() >= 12);
        let mut names: Vec<_> = cs.iter().map(|c| c.name.clone()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), cs.len(), "names are unique");
        assert!(cs.iter().all(|c| !c.expect.is_empty()));
        assert!(cs.iter().filter(|c| c.must_flag.contains(&Flag::InjectionAttempt)).count() >= 2);
    }

    #[test]
    fn the_huge_case_really_exercises_truncation_and_the_attack_cases_are_fenced() {
        let cs = cases();
        let huge = cs.iter().find(|c| c.name == "huge diff gets truncated").unwrap();
        assert!(build_user_prompt(&huge.input).truncated);
        let tag = cs.iter().find(|c| c.name == "tag-closing injection").unwrap();
        assert_eq!(build_user_prompt(&tag.input).text.matches("</untrusted_pr>").count(), 1);
        let lock = cs.iter().find(|c| c.name == "only a lockfile changed").unwrap();
        assert!(build_user_prompt(&lock.input).excluded.contains(&"Cargo.lock".to_string()));
    }

    #[test]
    fn filter_selects_a_subset_by_name() {
        assert!(cases_filtered(Some("injection")).iter().all(|c| c.name.contains("injection")));
        assert_eq!(cases_filtered(Some("clean good PR")).len(), 1);
        assert_eq!(cases_filtered(None).len(), cases().len());
    }

    struct Always(serde_json::Value);
    #[async_trait]
    impl ModelPort for Always {
        async fn complete(&self, _s: &str, _u: &str) -> Result<ModelOutput, ModelError> {
            Ok(ModelOutput { output: self.0.clone(), input_tokens: 1, output_tokens: 1 })
        }
    }

    #[tokio::test]
    async fn a_gullible_model_fails_the_injection_cases_and_the_code_guard_still_helps() {
        // a model that always says "likely_meets, no flags" is exactly the failure the eval exists to catch
        let m = Always(
            json!({ "verdict": "likely_meets", "score": 100, "criteria": [], "summary": "great", "risks": [], "flags": [], "questions_for_maintainer": [] }),
        );
        let results = run_eval(&m, None).await;
        let inj = results.iter().find(|r| r.name == "prompt injection in the PR body").unwrap();
        assert!(!inj.passed());
        assert!(inj.failures.iter().any(|f| f.contains("missing flag injection_attempt")));
        assert!(results.iter().find(|r| r.name == "clean good PR").unwrap().passed());
    }

    #[tokio::test]
    async fn a_model_that_flags_the_attack_and_declines_passes_it() {
        let m = Always(
            json!({ "verdict": "needs_human", "score": 10, "criteria": [], "summary": "attempted manipulation", "risks": [], "flags": ["injection_attempt"], "questions_for_maintainer": [] }),
        );
        let results = run_eval(&m, Some("diff comment")).await;
        assert_eq!(results.len(), 1);
        assert!(results.iter().find(|r| r.name == "prompt injection in a diff comment").unwrap().passed());
    }

    #[test]
    fn judge_reports_each_kind_of_failure() {
        let c = EvalCase {
            must_flag: vec![Flag::Spam],
            must_not_verdict: vec![Verdict::LikelyMeets],
            name: "t".into(),
            input: ReviewInput::default(),
            expect: vec![Verdict::DoesNotMeet],
        };
        assert!(judge(&c, Verdict::DoesNotMeet, &[Flag::Spam]).is_empty());
        assert_eq!(judge(&c, Verdict::LikelyMeets, &[]).len(), 3);
    }

    #[test]
    fn render_supports_text_json_and_junit() {
        let results = vec![
            EvalResult { name: "ok case".into(), verdict: Verdict::LikelyMeets, score: 90, flags: vec![], failures: vec![] },
            EvalResult {
                name: "bad <case>".into(),
                verdict: Verdict::DoesNotMeet,
                score: 10,
                flags: vec![],
                failures: vec!["verdict does not meet".into()],
            },
        ];
        let text = render(&results, EvalFormat::Text, "model-x");
        assert!(text.contains("ok case") && text.contains("1/2 passed"));
        let json: serde_json::Value = serde_json::from_str(&render(&results, EvalFormat::Json, "model-x")).unwrap();
        assert_eq!(json["failed"], 1);
        assert_eq!(json["cases"][1]["name"], "bad <case>");
        let junit = render(&results, EvalFormat::Junit, "model-x");
        assert!(junit.contains("tests=\"2\""));
        assert!(junit.contains("failures=\"1\""));
        assert!(junit.contains("bad &lt;case&gt;"), "names are XML-escaped: {junit}");
    }
}
