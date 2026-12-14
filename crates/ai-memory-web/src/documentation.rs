//! Product documentation embedded with the binary, independent of project memory.

use crate::markdown::HeadingSlugger;
use ai_memory_core::i18n::Language;
use serde::Serialize;

/// Translation subdirectories under `docs/`.
const TRANSLATION_DIRS: &[&str] = &["pt-BR", "zh-CN"];

#[derive(Clone, Copy, Serialize)]
pub(crate) struct Document {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    #[serde(skip)]
    pub body: &'static str,
    /// Repository path of the pt-BR translation, when the guide has one.
    #[serde(skip)]
    pub source_pt_br: Option<&'static str>,
    #[serde(skip)]
    pub body_pt_br: Option<&'static str>,
    /// Repository path of the zh-CN translation, when the guide has one.
    #[serde(skip)]
    pub source_zh_cn: Option<&'static str>,
    #[serde(skip)]
    pub body_zh_cn: Option<&'static str>,
}

impl Document {
    /// The guide in the reader's language; guides without a translation stay in English.
    pub fn body_for(&self, language: Language) -> &'static str {
        match language {
            Language::PortugueseBrazil => self.body_pt_br.unwrap_or(self.body),
            Language::ChineseSimplified => self.body_zh_cn.unwrap_or(self.body),
            Language::English => self.body,
        }
    }

    /// Repository path of the text [`Self::body_for`] returns, so relative links resolve from it.
    pub fn source_for(&self, language: Language) -> &'static str {
        match language {
            Language::PortugueseBrazil => self.source_pt_br.unwrap_or(self.source),
            Language::ChineseSimplified => self.source_zh_cn.unwrap_or(self.source),
            Language::English => self.source,
        }
    }
}

macro_rules! document {
    ($id:literal, $title:literal, $description:literal, $category:literal, $source:literal) => {
        Document {
            id: $id,
            title: $title,
            description: $description,
            category: $category,
            source: $source,
            body: include_str!(concat!("../../../", $source)),
            source_pt_br: None,
            body_pt_br: None,
            source_zh_cn: None,
            body_zh_cn: None,
        }
    };
    ($id:literal, $title:literal, $description:literal, $category:literal, $source:literal, pt $pt:literal) => {
        Document {
            id: $id,
            title: $title,
            description: $description,
            category: $category,
            source: $source,
            body: include_str!(concat!("../../../", $source)),
            source_pt_br: Some($pt),
            body_pt_br: Some(include_str!(concat!("../../../", $pt))),
            source_zh_cn: None,
            body_zh_cn: None,
        }
    };
    ($id:literal, $title:literal, $description:literal, $category:literal, $source:literal, pt $pt:literal, zh $zh:literal) => {
        Document {
            id: $id,
            title: $title,
            description: $description,
            category: $category,
            source: $source,
            body: include_str!(concat!("../../../", $source)),
            source_pt_br: Some($pt),
            body_pt_br: Some(include_str!(concat!("../../../", $pt))),
            source_zh_cn: Some($zh),
            body_zh_cn: Some(include_str!(concat!("../../../", $zh))),
        }
    };
}

pub(crate) const DOCUMENTS: &[Document] = &[
    document!(
        "features",
        "Features & activation",
        "What each feature does, prerequisites, how to enable it, and how to verify capture and access.",
        "Start here",
        "docs/features.md",
        pt "docs/pt-BR/features.md",
        zh "docs/zh-CN/features.md"
    ),
    document!(
        "install",
        "Installation & agent setup",
        "Native and Docker setup, client hooks, MCP, supported harnesses, and upgrades.",
        "Start here",
        "docs/install.md",
        pt "docs/pt-BR/install.md"
    ),
    document!(
        "usage",
        "Usage & dashboard",
        "Recall, handoffs, recovery, live token accounting, agent sessions, and the web inbox.",
        "Start here",
        "docs/usage.md",
        pt "docs/pt-BR/usage.md",
        zh "docs/zh-CN/usage.md"
    ),
    document!(
        "cookbook",
        "Task cookbook",
        "Practical recipes for capturing, recalling, importing, and coordinating work.",
        "Start here",
        "docs/cookbook.md",
        pt "docs/pt-BR/cookbook.md",
        zh "docs/zh-CN/cookbook.md"
    ),
    document!(
        "agent-messaging",
        "Agent inbox & messaging",
        "Shared and directed messages, browser sending, recipient identity, and claim-once delivery.",
        "Agent workflows",
        "docs/agent-messaging.md",
        pt "docs/pt-BR/agent-messaging.md",
        zh "docs/zh-CN/agent-messaging.md"
    ),
    document!(
        "managed-workstreams",
        "Managed sessions & workstreams",
        "Launch and resume agents with ai-memory run, profiles, auto-wiring, and cross-harness continuity.",
        "Agent workflows",
        "docs/managed-workstreams.md",
        pt "docs/pt-BR/managed-workstreams.md"
    ),
    document!(
        "marker-file",
        "Project routing & capture privacy",
        "Configure workspace/project identity and capture exclusions in .ai-memory.toml.",
        "Agent workflows",
        "docs/marker-file.md",
        pt "docs/pt-BR/marker-file.md"
    ),
    document!(
        "programmatic-memory",
        "Programmatic memory",
        "Use the public MCP protocol from applications and orchestrators.",
        "Agent workflows",
        "docs/programmatic-memory.md",
        pt "docs/pt-BR/programmatic-memory.md"
    ),
    document!(
        "external-lifecycle",
        "External lifecycle capture",
        "Connect orchestrators and the relay through the bounded lifecycle ingestion API.",
        "Agent workflows",
        "docs/external-lifecycle.md",
        pt "docs/pt-BR/external-lifecycle.md"
    ),
    document!(
        "llm-providers",
        "LLM & embedding providers",
        "Enable optional provider-backed consolidation, embeddings, authentication, and fallback chains.",
        "Learning & retrieval",
        "docs/llm-providers.md",
        pt "docs/pt-BR/llm-providers.md"
    ),
    document!(
        "llm-provider-fallback",
        "Provider fallback",
        "Configure an ordered provider chain and understand which failures may trigger fallback.",
        "Learning & retrieval",
        "docs/llm-provider-fallback.md",
        pt "docs/pt-BR/llm-provider-fallback.md"
    ),
    document!(
        "okf",
        "Portable wiki format",
        "Understand Markdown frontmatter, portable wiki layout, import, and format compatibility.",
        "Agent workflows",
        "docs/okf.md",
        pt "docs/pt-BR/okf.md"
    ),
    document!(
        "session-management",
        "Session management API",
        "Build and enable owned-session inspection and purge routes with human authentication.",
        "Access & integration",
        "docs/session-management.md",
        pt "docs/pt-BR/session-management.md"
    ),
    document!(
        "self-service-keys",
        "Self-service API keys",
        "Build and enable the optional API for users to manage their own native credentials.",
        "Access & integration",
        "docs/self-service-keys.md",
        pt "docs/pt-BR/self-service-keys.md"
    ),
    document!(
        "auto-improvement-loop",
        "Learning & proposal review",
        "Current learning behavior, approval settings, scheduler prerequisites, and detailed design history.",
        "Learning & retrieval",
        "docs/auto-improvement-loop.md",
        pt "docs/pt-BR/auto-improvement-loop.md"
    ),
    document!(
        "architecture",
        "Configuration & architecture",
        "The complete configuration reference, storage, retrieval signals, APIs, and operating boundaries.",
        "Operations",
        "docs/ARCHITECTURE.md",
        pt "docs/pt-BR/ARCHITECTURE.md"
    ),
    document!(
        "diagnostics",
        "Diagnostics & health",
        "Inspect capture, providers, logging, and server health when a feature is not reporting data.",
        "Operations",
        "docs/diagnostics.md",
        pt "docs/pt-BR/diagnostics.md"
    ),
    document!(
        "lifecycle-ops",
        "Backup, recovery & lifecycle",
        "Online backups, restore requirements, retention, moves, and scoped lifecycle operations.",
        "Operations",
        "docs/lifecycle-ops.md",
        pt "docs/pt-BR/lifecycle-ops.md"
    ),
    document!(
        "deploy",
        "Deployment",
        "Native and container deployment, environment settings, and persistent storage.",
        "Operations",
        "docs/deploy.md",
        pt "docs/pt-BR/deploy.md"
    ),
    document!(
        "https-via-proxy",
        "HTTPS & reverse proxy",
        "Configure TLS and proxy deployment while retaining authentication and host checks.",
        "Operations",
        "docs/https-via-proxy.md",
        pt "docs/pt-BR/https-via-proxy.md"
    ),
    document!(
        "management-ui",
        "Management console",
        "Build and enable the optional console, human login, session management, and API keys.",
        "Access & integration",
        "docs/management-ui.md",
        pt "docs/pt-BR/management-ui.md"
    ),
    document!(
        "security",
        "Security & authentication",
        "Authentication, authorization, sanitization, and deployment security guidance.",
        "Access & integration",
        "docs/security.md",
        pt "docs/pt-BR/security.md"
    ),
    document!(
        "sso",
        "SSO & enterprise identity",
        "OIDC device login, identity-provider configuration, and supported enterprise workflows.",
        "Access & integration",
        "docs/sso.md",
        pt "docs/pt-BR/sso.md"
    ),
    document!(
        "frontend-api",
        "HTTP API & agent-readable docs",
        "Read-only JSON endpoints, documentation access, custom frontends, and URL prefixes.",
        "Access & integration",
        "docs/frontend-api.md",
        pt "docs/pt-BR/frontend-api.md"
    ),
    document!(
        "changelog",
        "Changelog",
        "Unreleased changes and the current major release history, bundled with this build.",
        "Release history",
        "CHANGELOG.md"
    ),
    document!(
        "changelog-2x",
        "Changelog · 2.x",
        "Archived releases from the 2.x series.",
        "Release history",
        "docs/changelog/2.x.md"
    ),
    document!(
        "changelog-1x",
        "Changelog · 1.x",
        "Archived releases from the 1.x series.",
        "Release history",
        "docs/changelog/1.x.md"
    ),
    document!(
        "changelog-0x",
        "Changelog · 0.x",
        "Archived releases from the 0.x series.",
        "Release history",
        "docs/changelog/0.x.md"
    ),
];

pub(crate) fn find(id: &str) -> Option<&'static Document> {
    DOCUMENTS.iter().find(|doc| doc.id == id)
}

pub(crate) fn search(query: &str) -> Vec<&'static Document> {
    search_in(query, Language::English)
}

/// Search the guides in the reader's language; titles and descriptions stay English.
pub(crate) fn search_in(query: &str, language: Language) -> Vec<&'static Document> {
    let terms: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    if terms.is_empty() {
        return DOCUMENTS.iter().collect();
    }
    DOCUMENTS
        .iter()
        .filter(|doc| {
            let text = format!(
                "{} {} {} {}",
                doc.title,
                doc.description,
                doc.category,
                doc.body_for(language)
            )
            .to_lowercase();
            terms.iter().all(|term| text.contains(term))
        })
        .collect()
}

pub(crate) struct Release<'a> {
    pub id: &'a str,
    pub heading: &'a str,
    pub body: &'a str,
}

pub(crate) fn releases(body: &str) -> Vec<Release<'_>> {
    let mut starts = Vec::new();
    let mut offset = 0;
    for line in body.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix("## [")
            && let Some((id, _)) = rest.split_once(']')
        {
            starts.push((offset, id, line.trim()));
        }
        offset += line.len();
    }
    starts
        .iter()
        .enumerate()
        .map(|(i, &(start, id, heading))| Release {
            id,
            heading,
            body: &body[start..starts.get(i + 1).map_or(body.len(), |s| s.0)],
        })
        .collect()
}

/// Heading ids of a guide, in document order, as the renderer will emit them.
fn heading_ids(body: &str) -> Vec<String> {
    headings(body).into_iter().map(|(_, id)| id).collect()
}

/// `(level, id)` of every heading outside code fences, in document order.
fn headings(body: &str) -> Vec<(usize, String)> {
    let mut slugger = HeadingSlugger::default();
    let mut fence: Option<(char, usize)> = None;
    let mut ids = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len() - trimmed.len();
        let run = |c: char| trimmed.chars().take_while(|&x| x == c).count();
        let marker = ['`', '~'].into_iter().find(|&c| run(c) >= 3 && indent <= 3);
        if let Some(c) = marker {
            let rest = trimmed.trim_start_matches(c);
            match fence {
                None if c != '`' || !rest.contains('`') => fence = Some((c, run(c))),
                Some((open, len)) if open == c && run(c) >= len && rest.trim().is_empty() => {
                    fence = None;
                }
                _ => {}
            }
            continue;
        }
        if fence.is_some() || indent > 3 {
            continue;
        }
        let level = run('#');
        let Some(text) = trimmed[level..]
            .strip_prefix(' ')
            .filter(|_| (1..=6).contains(&level))
        else {
            continue;
        };
        let id = slugger.slugify(&strip_link_targets(text.trim().trim_end_matches('#')));
        ids.push((level, id));
    }
    ids
}

/// Keep link text and drop `(target)`, which the renderer does not put in a heading id.
fn strip_link_targets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        out.push_str(&rest[..at + 1]);
        match rest[at + 2..].find(')') {
            Some(close) => rest = &rest[at + 2 + close + 1..],
            None => return out + &rest[at + 1..],
        }
    }
    out + rest
}

/// Point a `guide#fragment` reference, written against the English headings, at the same
/// section of the translation the reader will get.
///
/// Translated headings have translated ids, so a fragment taken from the English guide would
/// land nowhere. Headings correspond one to one, so the section is found by position; when the
/// two guides disagree on structure the reference is left unchanged.
pub(crate) fn localize_guide(guide: &str, language: Language) -> String {
    let Some((id, fragment)) = guide.split_once('#') else {
        return guide.into();
    };
    let Some(doc) = find(id) else {
        return guide.into();
    };
    let translated = match language {
        Language::PortugueseBrazil => doc.body_pt_br,
        Language::ChineseSimplified => doc.body_zh_cn,
        Language::English => None,
    };
    let Some(translated) = translated else {
        return guide.into();
    };
    let english = heading_ids(doc.body);
    let localized = heading_ids(translated);
    match english.iter().position(|h| h == fragment) {
        Some(at) if english.len() == localized.len() => format!("{id}#{}", localized[at]),
        _ => guide.into(),
    }
}

/// Resolve repository links from a guide read from `source` without interpreting them as
/// project wiki paths. `source` may be a translation under `docs/pt-BR/`.
///
/// A translation links to its siblings by the same relative names the English guide uses, so a
/// target inside `docs/pt-BR/` is either a translated guide or, when no translation exists, the
/// English file one directory up.
pub(crate) fn link_from(source: &str, current_href: &str, target: &str) -> String {
    if target.starts_with('#') {
        return format!("{current_href}{target}");
    }
    if target.starts_with('/') || target.contains(':') || target.starts_with('\\') {
        return target.into();
    }
    let split = target.find(['#', '?']).unwrap_or(target.len());
    let (path, suffix) = target.split_at(split);
    let mut parts: Vec<_> = source.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return "#".into();
                }
            }
            part => parts.push(part),
        }
    }
    let mut normalized = parts.join("/");
    if matches!(parts.as_slice(), ["docs", dir, ..] if TRANSLATION_DIRS.contains(dir)) {
        if let Some(known) = DOCUMENTS.iter().find(|d| {
            d.source_pt_br == Some(normalized.as_str())
                || d.source_zh_cn == Some(normalized.as_str())
        }) {
            return format!("docs/{}{suffix}", known.id);
        }
        // No translation (or a directory link to the translation folder itself):
        // fall back to the English file/directory next to the translations.
        parts.remove(1);
        normalized = parts.join("/");
    }
    if let Some(known) = DOCUMENTS
        .iter()
        .find(|d| d.source == normalized || d.source == path.trim_start_matches("./"))
    {
        return format!("docs/{}{suffix}", known.id);
    }
    if normalized == "docs/changelog" {
        return format!("docs/changelog{suffix}");
    }
    let encoded = parts
        .iter()
        .map(|p| crate::templates::encode_segment(p))
        .collect::<Vec<_>>()
        .join("/");
    format!(
        "https://github.com/akitaonrails/ai-memory/{}/main/{encoded}{suffix}",
        if path.ends_with('/') { "tree" } else { "blob" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_translation_keeps_the_heading_structure_of_the_english_guide() {
        let levels = |body| {
            headings(body)
                .into_iter()
                .map(|(l, _)| l)
                .collect::<Vec<_>>()
        };
        for doc in DOCUMENTS {
            for (lang, translated) in [("pt-BR", doc.body_pt_br), ("zh-CN", doc.body_zh_cn)] {
                let Some(translated) = translated else {
                    continue;
                };
                assert_eq!(
                    levels(doc.body),
                    levels(translated),
                    "{} ({lang}): anchors are remapped by heading position, so the heading levels must match",
                    doc.id
                );
            }
        }
    }

    #[test]
    fn guide_sections_follow_the_reader_language() {
        let pt = localize_guide(
            "features#token-accounting-and-investigation",
            Language::PortugueseBrazil,
        );
        assert_ne!(pt, "features#token-accounting-and-investigation");
        assert!(pt.starts_with("features#"));
        assert!(
            heading_ids(find("features").unwrap().body_pt_br.unwrap())
                .contains(&pt["features#".len()..].to_owned()),
            "{pt} must be a heading id of the translated guide"
        );
        let zh = localize_guide(
            "features#token-accounting-and-investigation",
            Language::ChineseSimplified,
        );
        assert_ne!(zh, "features#token-accounting-and-investigation");
        assert!(zh.starts_with("features#"));
        assert!(
            heading_ids(find("features").unwrap().body_zh_cn.unwrap())
                .contains(&zh["features#".len()..].to_owned()),
            "{zh} must be a heading id of the translated guide"
        );
        assert_eq!(
            localize_guide(
                "features#token-accounting-and-investigation",
                Language::English
            ),
            "features#token-accounting-and-investigation"
        );
        // Unknown guide, unknown fragment and no fragment are passed through untouched.
        for same in ["nope#x", "features#not-a-heading", "features"] {
            assert_eq!(localize_guide(same, Language::PortugueseBrazil), same);
            assert_eq!(localize_guide(same, Language::ChineseSimplified), same);
        }
        // A guide with no translation keeps its English fragment.
        for untranslated in ["changelog#unreleased", "install#windows"] {
            assert_eq!(
                localize_guide(untranslated, Language::ChineseSimplified),
                untranslated
            );
        }
        assert_eq!(
            localize_guide("changelog#unreleased", Language::PortugueseBrazil),
            "changelog#unreleased"
        );
    }

    #[test]
    fn translated_guides_resolve_siblings_repository_files_and_untranslated_guides() {
        for from in ["docs/pt-BR/usage.md", "docs/zh-CN/usage.md"] {
            assert_eq!(
                link_from(from, "docs/usage", "features.md"),
                "docs/features",
                "{from}"
            );
            assert_eq!(
                link_from(from, "docs/usage", "install.md#x"),
                "docs/install#x",
                "{from}"
            );
            assert_eq!(
                link_from(from, "docs/usage", "../../SECURITY.md"),
                "https://github.com/akitaonrails/ai-memory/blob/main/SECURITY.md",
                "{from}"
            );
            assert_eq!(
                link_from(from, "docs/usage", "macos.md#scenario-d-menu-bar-app"),
                "https://github.com/akitaonrails/ai-memory/blob/main/docs/macos.md#scenario-d-menu-bar-app",
                "{from}"
            );
            assert_eq!(
                link_from(from, "docs/usage", "#section"),
                "docs/usage#section",
                "{from}"
            );
            // Escaping out of the repository is still refused.
            assert_eq!(link_from(from, "docs/usage", "../../../x.md"), "#", "{from}");
        }
    }

    #[test]
    fn prop_link_from_never_escapes_or_leaks_locale_dir() {
        fn next_u64(seed: &mut u64) -> u64 {
            *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = *seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        let mut seed: u64 = 0xBB67_AE85_84CA_A73B;

        // Explicit regression for Counterexample #3: directory links inside a
        // translation folder must fall back to `docs`, never `docs/zh-CN` or `docs/pt-BR`.
        for from in ["docs/pt-BR/usage.md", "docs/zh-CN/usage.md"] {
            assert_eq!(
                link_from(from, "docs/usage", "./"),
                "https://github.com/akitaonrails/ai-memory/tree/main/docs",
                "{from}"
            );
            assert_eq!(
                link_from(from, "docs/usage", "."),
                "https://github.com/akitaonrails/ai-memory/blob/main/docs",
                "{from}"
            );
            assert_eq!(
                link_from(from, "docs/usage", "../zh-CN"),
                "https://github.com/akitaonrails/ai-memory/blob/main/docs",
                "{from}"
            );
            assert_eq!(
                link_from(from, "docs/usage", "../pt-BR/"),
                "https://github.com/akitaonrails/ai-memory/tree/main/docs",
                "{from}"
            );
        }

        let segments = [
            "",
            ".",
            "..",
            "features.md",
            "usage.md",
            "install.md",
            "macos.md",
            "SECURITY.md",
            "companions",
            "README.md",
        ];
        let suffixes = ["", "#section", "#锚点-1", "?tab=readme"];
        for case in 0..500u64 {
            let from = if case % 2 == 0 {
                "docs/zh-CN/usage.md"
            } else {
                "docs/pt-BR/usage.md"
            };
            let len = (next_u64(&mut seed) % 6) + 1;
            let mut path_parts = Vec::with_capacity(len as usize);
            for _ in 0..len {
                path_parts.push(segments[(next_u64(&mut seed) as usize) % segments.len()]);
            }
            let trailing_slash = if next_u64(&mut seed) % 3 == 0 { "/" } else { "" };
            let suffix = suffixes[(next_u64(&mut seed) as usize) % suffixes.len()];
            let raw_path = path_parts.join("/");
            let rel_path = raw_path.trim_start_matches('/');
            if rel_path.is_empty() && trailing_slash.is_empty() {
                continue;
            }
            let target = format!("{rel_path}{trailing_slash}{suffix}");
            if target.starts_with('/') {
                continue;
            }
            let resolved = link_from(from, "docs/usage", &target);

            assert!(
                !resolved.contains("/../") && !resolved.starts_with(".."),
                "case {case}: unresolved dot-dot in {resolved} (from target {target:?})"
            );
            if resolved.starts_with("https://github.com/") {
                assert!(
                    !resolved.contains("/docs/zh-CN") && !resolved.contains("/docs/pt-BR"),
                    "case {case}: leaked locale directory in GitHub fallback {resolved} (target {target:?})"
                );
            }
        }
    }

    #[test]
    fn prop_rendered_html_heading_ids_match_localize_guide_for_all_translations() {
        use std::collections::{HashMap, HashSet};

        // 1. Verify 1:1 exact parity between `documentation::heading_ids` and the
        //    actual `markdown::render_reference_document` HTML outline for every
        //    document (English, pt-BR, zh-CN), and that `localize_guide` always
        //    lands on a real rendered HTML heading id.
        let mut rendered_ids_by_doc_zh: HashMap<&str, HashSet<String>> = HashMap::new();
        for doc in DOCUMENTS {
            let en_rendered = crate::markdown::render_reference_document(doc.body, |url| {
                link_from(doc.source, &format!("docs/{}", doc.id), url)
            });
            let en_outline_ids: Vec<String> =
                en_rendered.outline.iter().map(|e| e.id.clone()).collect();
            assert_eq!(
                heading_ids(doc.body),
                en_outline_ids,
                "{} (en): heading_ids() must match rendered markdown outline",
                doc.id
            );

            for (lang, source_opt, body_opt) in [
                (Language::PortugueseBrazil, doc.source_pt_br, doc.body_pt_br),
                (Language::ChineseSimplified, doc.source_zh_cn, doc.body_zh_cn),
            ] {
                let (Some(source), Some(body)) = (source_opt, body_opt) else {
                    if lang == Language::ChineseSimplified {
                        rendered_ids_by_doc_zh
                            .insert(doc.id, en_outline_ids.iter().cloned().collect());
                    }
                    continue;
                };
                let rendered = crate::markdown::render_reference_document(body, |url| {
                    link_from(source, &format!("docs/{}", doc.id), url)
                });
                let outline_ids: Vec<String> =
                    rendered.outline.iter().map(|e| e.id.clone()).collect();
                assert_eq!(
                    heading_ids(body),
                    outline_ids,
                    "{} ({lang:?}): heading_ids() must match rendered markdown outline",
                    doc.id
                );
                let id_set: HashSet<String> = outline_ids.iter().cloned().collect();
                for en_id in &en_outline_ids {
                    let mapped = localize_guide(&format!("{}#{en_id}", doc.id), lang);
                    let (_, frag) = mapped
                        .split_once('#')
                        .expect("localize_guide preserves fragment");
                    assert!(
                        id_set.contains(frag),
                        "{} ({lang:?}): localize_guide({en_id}) -> {mapped} not in rendered HTML outline",
                        doc.id
                    );
                    assert!(
                        rendered.html.contains(&format!(r#"id="{frag}""#)),
                        "{} ({lang:?}): rendered HTML missing id=\"{frag}\"",
                        doc.id
                    );
                }
                if lang == Language::ChineseSimplified {
                    rendered_ids_by_doc_zh.insert(doc.id, id_set);
                }
            }
        }

        // 2. Verify every rendered internal `href="docs/<id>#<frag>"` link across
        //    all zh-CN guides lands on an existing heading id of the target guide
        //    (percent-decoding non-ASCII UTF-8 fragments just as browsers do).
        fn percent_decode(input: &str) -> String {
            let bytes = input.as_bytes();
            let mut out = Vec::with_capacity(bytes.len());
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'%'
                    && i + 2 < bytes.len()
                    && let (Some(hi), Some(lo)) = (
                        (bytes[i + 1] as char).to_digit(16),
                        (bytes[i + 2] as char).to_digit(16),
                    )
                {
                    out.push(((hi << 4) | lo) as u8);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            String::from_utf8(out).expect("valid UTF-8 fragment")
        }
        for doc in DOCUMENTS {
            let (Some(source), Some(body)) = (doc.source_zh_cn, doc.body_zh_cn) else {
                continue;
            };
            let current_href = format!("docs/{}", doc.id);
            let rendered = crate::markdown::render_reference_document(body, |url| {
                link_from(source, &current_href, url)
            });
            let mut rest = rendered.html.as_str();
            while let Some(pos) = rest.find(r#"href="docs/"#) {
                let after = &rest[pos + r#"href="docs/"#.len()..];
                let end = after.find('"').unwrap();
                let href = &after[..end];
                rest = &after[end..];
                if let Some((target_id, frag)) = href.split_once('#')
                    && let Some(valid_ids) = rendered_ids_by_doc_zh.get(target_id)
                {
                    let decoded = percent_decode(frag);
                    assert!(
                        valid_ids.contains(&decoded),
                        "{} (zh-CN): broken rendered internal anchor href=\"docs/{href}\" (decoded #{decoded})",
                        doc.id
                    );
                }
            }
        }
    }
}
