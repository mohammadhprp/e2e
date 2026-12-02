//! Render the offline report without performing filesystem or network I/O.

use crate::result::{Outcome, Run};
use std::fmt::Write as _;

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

pub(crate) fn render_html(run: &Run) -> String {
    let (passed, failed) = run.counts();
    let mut html = String::from(include_str!("report-head.html"));
    let verdict = if failed == 0 {
        Outcome::Passed
    } else {
        Outcome::Failed
    };
    write!(html, "<header class=\"masthead\"><p class=\"brand\"><span aria-hidden=\"true\">⇥</span> e2e</p>\
        <h1>Scenario trace</h1><p class=\"verdict {}\">{}</p>\
        <dl class=\"run-meta\"><div><dt>Environment</dt><dd>{}</dd></div>\
        <div><dt>Started</dt><dd><time datetime=\"{}\">{}</time></dd></div>\
        <div><dt>Duration</dt><dd>{} ms</dd></div></dl></header>\
        <section aria-labelledby=\"scenario-title\"><div class=\"section-head\"><h2 id=\"scenario-title\">Scenarios</h2>\
        <p><span class=\"passed\">{passed} passed</span><span class=\"failed\">{failed} failed</span></p></div>",
        verdict.label(), if failed == 0 { "All scenarios passed" } else { "Run failed" },
        escape(&run.environment), run.started_at.to_rfc3339(), run.started_at.format("%d %b %Y, %H:%M:%S UTC"),
        run.duration_ms).expect("writing to a String cannot fail");
    for scenario in &run.scenarios {
        write!(html, "<details{}><summary><span class=\"scenario-title\"><small>{}</small><strong>{}</strong></span>\
            <span class=\"status {}\">{}</span><span class=\"duration\">{} ms</span><span class=\"toggle\" aria-hidden=\"true\"></span>\
            </summary><ol class=\"trace\" role=\"list\">",
            if scenario.outcome == Outcome::Failed || run.scenarios.len() == 1 { " open" } else { "" },
            escape(&scenario.suite), escape(&scenario.name), scenario.outcome.label(), scenario.outcome.label(),
            scenario.duration_ms).expect("writing to a String cannot fail");
        for (index, step) in scenario.steps.iter().enumerate() {
            let actual = step
                .status
                .map_or_else(|| "No response".into(), |status| status.to_string());
            write!(html, "<li class=\"step {}\"><span class=\"ordinal\" aria-hidden=\"true\">{:02}</span><div class=\"step-content\">\
                <div class=\"step-heading\"><code class=\"method\">{}</code><strong>{}</strong>{}<span class=\"status {}\">{}</span></div>\
                <dl class=\"facts\"><div><dt>Expected HTTP</dt><dd>{}</dd></div>\
                <div><dt>Actual</dt><dd>{actual}</dd></div><div><dt>Duration</dt><dd>{} ms</dd></div></dl>",
                step.outcome.label(), index + 1, escape(&step.method), escape(&step.name),
                if step.cleanup { " <span class=\"tag\">Cleanup</span>" } else { "" },
                step.outcome.label(), step.outcome.label(), step.expected_status.map_or_else(|| "—".to_string(), |s| s.to_string()), step.duration_ms)
                .expect("writing to a String cannot fail");
            for message in &step.messages {
                write!(html, "<p class=\"message\">{}</p>", escape(message))
                    .expect("writing to a String cannot fail");
            }
            html.push_str("</div></li>");
        }
        html.push_str("</ol></details>");
    }
    write!(
        html,
        "</section><footer><p>Request URLs, header values and bodies are not stored.</p>\
        <p>Run ID <code>{}</code></p></footer></main></body></html>",
        escape(&run.id)
    )
    .expect("writing to a String cannot fail");
    html
}
