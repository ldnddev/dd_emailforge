//! Four `init --from` templates and the files written next to `template.json`.
use std::fs;
use std::path::{Path, PathBuf};

use clap::ValueEnum;

use crate::model::{
    BodyNode, ColumnChild, EmailArticle, EmailCta, EmailFooter, EmailHeader, EmailHero,
    ImagePosition, JsonExtra, MjButton, MjColumn, MjSection, MjText, SectionChild, Template,
    WebFont,
};
use crate::storage;

const DUMMY: &str = "https://dummyimage.com/600x240/0F1114/FFAF46";
const DUMMY_LOGO: &str = "https://dummyimage.com/320x80/0F1114/FFAF46";
const SYSTEM_FONT: &str = "Arial, Helvetica, sans-serif";
const RALEWAY_HREF: &str =
    "https://fonts.googleapis.com/css2?family=Raleway:wght@400;700&display=swap";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum StarterKind {
    #[default]
    Welcome,
    Newsletter,
    Promo,
    Transactional,
}

impl StarterKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Newsletter => "newsletter",
            Self::Promo => "promo",
            Self::Transactional => "transactional",
        }
    }

    /// One line for the New dialog and the empty screen.
    pub fn summary(self) -> &'static str {
        match self {
            Self::Welcome => "A hero, two notes, and a call to action.",
            Self::Newsletter => "A digest with two stories.",
            Self::Promo => "A sale, a shop button, and one item.",
            Self::Transactional => "An order receipt and a view-order button.",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Welcome => Self::Newsletter,
            Self::Newsletter => Self::Promo,
            Self::Promo => Self::Transactional,
            Self::Transactional => Self::Welcome,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Welcome => Self::Transactional,
            Self::Newsletter => Self::Welcome,
            Self::Promo => Self::Newsletter,
            Self::Transactional => Self::Promo,
        }
    }
}

impl Template {
    pub fn starter(kind: StarterKind, name: &str) -> Self {
        match kind {
            StarterKind::Welcome => welcome(name),
            StarterKind::Newsletter => newsletter(name),
            StarterKind::Promo => promo(name),
            StarterKind::Transactional => transactional(name),
        }
    }
}

/// Files already in `dir` that `init` would replace. `images` counts only when
/// it exists and is not a directory.
#[derive(Debug)]
pub struct InitConflict {
    pub names: Vec<String>,
    pub suggested: PathBuf,
}

impl std::fmt::Display for InitConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "refusing to change this folder; in the way: {}. A free folder is {}",
            self.names.join(", "),
            self.suggested.display()
        )
    }
}

impl std::error::Error for InitConflict {}

pub fn format_init_conflict(requested: &Path, conflict: &InitConflict) -> String {
    format!(
        "Left {} unchanged.\nIn the way: {}.\nNothing was written.\nCreate the template in {} instead:\n  dd_emailforge init {}",
        requested.display(),
        conflict.names.join(", "),
        conflict.suggested.display(),
        quote_path(&conflict.suggested)
    )
}

fn quote_path(path: &Path) -> String {
    let text = path.display().to_string();
    if text.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        text
    }
}

fn colliding_names(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for file in ["template.json", "package.json", ".gitignore"] {
        if dir.join(file).exists() {
            names.push(file.to_string());
        }
    }
    let images = dir.join("images");
    if images.exists() && !images.is_dir() {
        names.push("images".to_string());
    }
    names
}

/// `<dir>-2`, then `-3`, skipping any path that already exists.
pub fn suggest_init_dir(dir: &Path) -> PathBuf {
    let parent = dir.parent().unwrap_or(Path::new(""));
    let stem = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| name != "." && name != "..")
        .unwrap_or_else(|| "template".to_string());
    for n in 2..10_000 {
        let candidate = parent.join(format!("{stem}-{n}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{stem}-2"))
}

/// Create a template folder: `template.json`, `package.json`, `.gitignore`, `images/.gitkeep`.
/// Checks every destination first. A collision writes nothing and returns [`InitConflict`].
pub fn init_template_dir(dir: &Path, kind: StarterKind) -> anyhow::Result<PathBuf> {
    write_starter(dir, kind, None)
}

fn write_starter(
    dir: &Path,
    kind: StarterKind,
    fail_after_files: Option<usize>,
) -> anyhow::Result<PathBuf> {
    let names = colliding_names(dir);
    if !names.is_empty() {
        return Err(InitConflict {
            names,
            suggested: suggest_init_dir(dir),
        }
        .into());
    }

    let mut created_files = Vec::new();
    let mut created_dirs = Vec::new();
    let outcome = (|| -> anyhow::Result<PathBuf> {
        if !dir.exists() {
            fs::create_dir_all(dir)?;
            created_dirs.push(dir.to_path_buf());
        }
        let slug = folder_slug(dir);
        let json = dir.join("template.json");
        let template = Template::starter(kind, &slug);
        storage::save_template(&json, &template)?;
        created_files.push(json.clone());
        fail_after(&created_files, fail_after_files)?;

        let pkg = dir.join("package.json");
        fs::write(&pkg, package_json(&slug))?;
        created_files.push(pkg);
        fail_after(&created_files, fail_after_files)?;

        let ignore = dir.join(".gitignore");
        fs::write(&ignore, TEMPLATE_GITIGNORE)?;
        created_files.push(ignore);
        fail_after(&created_files, fail_after_files)?;

        let images = dir.join("images");
        if !images.exists() {
            fs::create_dir(&images)?;
            created_dirs.push(images.clone());
        }
        let keep = images.join(".gitkeep");
        if !keep.exists() {
            fs::write(&keep, "")?;
            created_files.push(keep);
            fail_after(&created_files, fail_after_files)?;
        }
        Ok(json)
    })();

    if outcome.is_err() {
        for path in created_files.iter().rev() {
            let _ = fs::remove_file(path);
        }
        for path in created_dirs.iter().rev() {
            let _ = fs::remove_dir(path);
        }
    }
    outcome
}

fn fail_after(created_files: &[PathBuf], fail_after_files: Option<usize>) -> anyhow::Result<()> {
    if fail_after_files == Some(created_files.len()) {
        anyhow::bail!("simulated init write failure");
    }
    Ok(())
}

/// Printed after a successful `init`. Local `npm install` is optional when
/// `mjml` is already on PATH (global or otherwise).
pub fn init_next_steps(dir: &Path) -> String {
    let mut message = format!("cd {}\n", dir.display());
    if !crate::mjml::mjml_on_path() {
        message.push_str("npm install\n");
    }
    message.push_str("dd_emailforge .\n");
    message
}

pub fn folder_slug(dir: &Path) -> String {
    let raw = dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "template".into());
    let slug: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "template".into()
    } else {
        slug
    }
}

fn package_json(slug: &str) -> String {
    format!(
        "{{\n  \"name\": \"{slug}\",\n  \"private\": true,\n  \"description\": \"dd_emailforge template — official MJML 5 compiler pin\",\n  \"devDependencies\": {{\n    \"mjml\": \"^5.4.0\"\n  }}\n}}\n"
    )
}

const TEMPLATE_GITIGNORE: &str = ".preview/\nnode_modules/\ntemplate.json.backup\n";

fn base(name: &str, subject: &str, preheader: &str) -> Template {
    let mut t = Template::minimal();
    t.name = name.to_string();
    t.subject = subject.to_string();
    t.preheader = preheader.to_string();
    t.head.title = subject.to_string();
    t.head.json_ld.clear();
    t.head.css.clear();
    t.head.css_inline = false;
    t.brand.font_family = SYSTEM_FONT.into();
    t
}

fn header() -> EmailHeader {
    EmailHeader {
        logo_src: DUMMY_LOGO.into(),
        logo_alt: "Logo".into(),
        logo_href: Some("https://example.com".into()),
        logo_width: "160px".into(),
        background_color: None,
        extra: JsonExtra::new(),
    }
}

fn hero(heading: &str, subheading: &str) -> EmailHero {
    EmailHero {
        image_src: DUMMY.into(),
        image_alt: heading.into(),
        heading: heading.into(),
        subheading: subheading.into(),
        background_color: None,
        extra: JsonExtra::new(),
    }
}

fn cta(heading: &str, copy: &str, label: &str) -> EmailCta {
    EmailCta {
        heading: heading.into(),
        copy: copy.into(),
        button_label: label.into(),
        button_href: "https://example.com".into(),
        background_color: None,
        extra: JsonExtra::new(),
    }
}

fn article(title: &str, copy: &str) -> EmailArticle {
    EmailArticle {
        image_src: DUMMY.into(),
        image_alt: title.into(),
        title: title.into(),
        copy: copy.into(),
        link_label: "Read more".into(),
        link_href: "https://example.com".into(),
        image_position: ImagePosition::Top,
        extra: JsonExtra::new(),
    }
}

fn marketing_footer() -> EmailFooter {
    EmailFooter {
        company_name: "Example Co".into(),
        address_lines: vec!["123 Main St".into(), "Springfield, IL 62701".into()],
        unsubscribe_label: "Unsubscribe".into(),
        unsubscribe_href: "*|UNSUB|*".into(),
        social: Vec::new(),
        copyright: Some("© Example Co".into()),
        extra: JsonExtra::new(),
    }
}

fn transactional_footer() -> EmailFooter {
    EmailFooter {
        company_name: "Example Co".into(),
        address_lines: vec!["123 Main St".into(), "Springfield, IL 62701".into()],
        unsubscribe_label: String::new(),
        unsubscribe_href: String::new(),
        social: Vec::new(),
        copyright: Some("© Example Co".into()),
        extra: JsonExtra::new(),
    }
}

fn text_col(width: &str, content: &str) -> SectionChild {
    SectionChild::MjColumn(MjColumn {
        width: Some(width.into()),
        background_color: None,
        padding: None,
        inner_background_color: None,
        components: vec![ColumnChild::MjText(MjText {
            content: content.into(),
            align: None,
            font_size: None,
            font_family: None,
            color: None,
            padding: None,
            ..Default::default()
        })],
        ..Default::default()
    })
}

fn welcome(name: &str) -> Template {
    let mut t = base(name, "You're in.", "Here's what happens next.");
    t.head.fonts.push(WebFont {
        name: "Raleway".into(),
        href: RALEWAY_HREF.into(),
        extra: JsonExtra::new(),
    });
    t.brand.font_family = "Raleway, Arial, Helvetica, sans-serif".into();
    t.body.nodes = vec![
        BodyNode::EmailHeader(header()),
        BodyNode::EmailHero(hero("You're in.", "Thanks for joining us.")),
        BodyNode::MjSection(MjSection {
            background_color: None,
            padding: None,
            full_width: false,
            children: vec![
                text_col("50%", "What you get: a weekly note, no spam."),
                text_col("50%", "What we need: nothing else. You're set."),
            ],
            ..Default::default()
        }),
        BodyNode::EmailCta(cta(
            "Start here",
            "Open the app and pick a template.",
            "Open the app",
        )),
        BodyNode::EmailFooter(marketing_footer()),
    ];
    t
}

fn newsletter(name: &str) -> Template {
    let mut t = base(name, "This week", "Two reads worth your time.");
    t.body.nodes = vec![
        BodyNode::EmailHeader(header()),
        BodyNode::EmailHero(hero("This week", "A short digest.")),
        BodyNode::EmailArticle(article(
            "Story one",
            "The first piece from this week's roundup.",
        )),
        BodyNode::EmailArticle(article(
            "Story two",
            "The second piece, same length, same dummyimage.",
        )),
        BodyNode::EmailCta(cta(
            "See all",
            "The full archive is on the site.",
            "Archive",
        )),
        BodyNode::EmailFooter(marketing_footer()),
    ];
    t
}

fn promo(name: &str) -> Template {
    let mut t = base(
        name,
        "30% off this week",
        "A short window. That's the point.",
    );
    t.body.nodes = vec![
        BodyNode::EmailHeader(header()),
        BodyNode::EmailHero(hero("30% off", "This week only.")),
        BodyNode::EmailCta(cta(
            "Shop the sale",
            "Discount applies at checkout.",
            "Shop now",
        )),
        BodyNode::EmailArticle(article(
            "Featured product",
            "One item. Dummyimage placeholder. Swap it in the TUI.",
        )),
        BodyNode::EmailFooter(marketing_footer()),
    ];
    t
}

fn transactional(name: &str) -> Template {
    let mut t = base(name, "Your receipt", "Order confirmed.");
    t.body.nodes = vec![
        BodyNode::EmailHeader(header()),
        BodyNode::MjSection(MjSection {
            background_color: None,
            padding: None,
            full_width: false,
            children: vec![SectionChild::MjColumn(MjColumn {
                width: Some("100%".into()),
                background_color: None,
                padding: None,
                inner_background_color: None,
                components: vec![
                    ColumnChild::MjText(MjText {
                        content: "Thanks — your order is confirmed.".into(),
                        align: None,
                        font_size: None,
                        font_family: None,
                        color: None,
                        padding: None,
                        ..Default::default()
                    }),
                    ColumnChild::MjButton(MjButton {
                        content: "View order".into(),
                        href: "https://example.com/orders/1".into(),
                        background_color: None,
                        color: None,
                        align: None,
                        font_family: None,
                        border_radius: None,
                        width: None,
                        padding: None,
                        ..Default::default()
                    }),
                ],
                ..Default::default()
            })],
            ..Default::default()
        }),
        BodyNode::EmailFooter(transactional_footer()),
    ];
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::validate_template;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("dd_emailforge_init_{}_{}", std::process::id(), n));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn init_writes_expected_files() {
        let dir = temp_dir().join("welcome-email");
        let json = init_template_dir(&dir, StarterKind::Welcome).unwrap();
        assert!(json.is_file());
        assert!(dir.join("package.json").is_file());
        assert!(dir.join(".gitignore").is_file());
        assert!(dir.join("images/.gitkeep").is_file());
        let pkg = fs::read_to_string(dir.join("package.json")).unwrap();
        assert!(pkg.contains("\"mjml\": \"^5.4.0\""));
        assert!(pkg.contains("\"name\": \"welcome-email\""));
        let gi = fs::read_to_string(dir.join(".gitignore")).unwrap();
        assert!(gi.contains(".preview/"));
        assert!(gi.contains("node_modules/"));
        assert!(gi.contains("template.json.backup"));
        let t = storage::load_template(&json).unwrap();
        assert_eq!(t.name, "welcome-email");
        assert_eq!(t.version, 1);
        assert!(t.head.json_ld.is_empty());
        assert!(t.head.css.is_empty());
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn init_next_steps_mentions_global_mjml() {
        let msg = init_next_steps(Path::new("welcome-email"));
        assert!(msg.contains("cd welcome-email\n"), "{msg}");
        assert!(msg.contains("dd_emailforge .\n"), "{msg}");
        if crate::mjml::mjml_on_path() {
            assert!(!msg.contains("npm install"), "{msg}");
        } else {
            assert!(msg.contains("npm install\n"), "{msg}");
        }
    }

    #[test]
    fn init_refuses_overwrite() {
        let dir = temp_dir().join("exists");
        init_template_dir(&dir, StarterKind::Welcome).unwrap();
        let pkg_before = fs::read(dir.join("package.json")).unwrap();
        let ignore_before = fs::read(dir.join(".gitignore")).unwrap();
        let err = init_template_dir(&dir, StarterKind::Promo).unwrap_err();
        let conflict = err.downcast_ref::<InitConflict>().expect("conflict");
        assert_eq!(
            conflict.names,
            vec![
                "template.json".to_string(),
                "package.json".to_string(),
                ".gitignore".to_string()
            ]
        );
        assert!(err.to_string().contains("refusing to change"));
        assert_eq!(fs::read(dir.join("package.json")).unwrap(), pkg_before);
        assert_eq!(fs::read(dir.join(".gitignore")).unwrap(), ignore_before);
        assert_eq!(conflict.suggested, dir.parent().unwrap().join("exists-2"));
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn init_does_not_replace_package_json() {
        let dir = temp_dir().join("pkg");
        fs::create_dir_all(&dir).unwrap();
        let original = b"{\"name\":\"keep\"}\n";
        fs::write(dir.join("package.json"), original).unwrap();
        let err = init_template_dir(&dir, StarterKind::Promo).unwrap_err();
        let conflict = err.downcast_ref::<InitConflict>().expect("conflict");
        assert_eq!(conflict.names, vec!["package.json".to_string()]);
        assert_eq!(fs::read(dir.join("package.json")).unwrap(), original);
        assert!(!dir.join("template.json").exists());
        assert!(!dir.join(".gitignore").exists());
        let report = format_init_conflict(&dir, conflict);
        assert!(report.contains("package.json"));
        assert!(report.contains("pkg-2"));
        assert!(report.contains("Nothing was written"));
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn init_leaves_gitignore_and_images_file_untouched() {
        let dir = temp_dir().join("assets");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(".gitignore"), "keep-me\n").unwrap();
        fs::write(dir.join("images"), "not-a-dir").unwrap();
        let ignore_before = fs::read(dir.join(".gitignore")).unwrap();
        let images_before = fs::read(dir.join("images")).unwrap();
        let err = init_template_dir(&dir, StarterKind::Welcome).unwrap_err();
        let conflict = err.downcast_ref::<InitConflict>().expect("conflict");
        assert!(conflict.names.iter().any(|name| name == ".gitignore"));
        assert!(conflict.names.iter().any(|name| name == "images"));
        assert!(!dir.join("template.json").exists());
        assert_eq!(fs::read(dir.join(".gitignore")).unwrap(), ignore_before);
        assert_eq!(fs::read(dir.join("images")).unwrap(), images_before);
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn suggest_skips_taken_names() {
        let parent = temp_dir();
        let dir = parent.join("welcome");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("package.json"), "keep").unwrap();
        fs::create_dir_all(parent.join("welcome-2")).unwrap();
        let err = init_template_dir(&dir, StarterKind::Welcome).unwrap_err();
        let conflict = err.downcast_ref::<InitConflict>().expect("conflict");
        assert_eq!(conflict.suggested, parent.join("welcome-3"));
        assert!(!parent.join("welcome-3").exists());
        assert_eq!(
            fs::read_to_string(dir.join("package.json")).unwrap(),
            "keep"
        );
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn failed_init_rolls_back_and_retries() {
        let dir = temp_dir().join("partial");
        let err = write_starter(&dir, StarterKind::Welcome, Some(1)).unwrap_err();
        assert!(err.to_string().contains("simulated init write failure"));
        assert!(!dir.join("template.json").exists());
        assert!(!dir.join("package.json").exists());
        assert!(!dir.join(".gitignore").exists());
        let json = init_template_dir(&dir, StarterKind::Welcome).unwrap();
        assert!(json.is_file());
        assert!(dir.join("package.json").is_file());
        assert!(dir.join(".gitignore").is_file());
        assert!(dir.join("images/.gitkeep").is_file());
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn all_starters_validate() {
        for kind in [
            StarterKind::Welcome,
            StarterKind::Newsletter,
            StarterKind::Promo,
            StarterKind::Transactional,
        ] {
            let t = Template::starter(kind, kind.as_str());
            let report = validate_template(&t);
            assert!(
                report.errors.is_empty(),
                "{} errors: {:?}",
                kind.as_str(),
                report.errors
            );
        }
    }

    #[test]
    fn transactional_is_f3_clean() {
        let t = Template::starter(StarterKind::Transactional, "receipt");
        let report = validate_template(&t);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        match t.body.nodes.last() {
            Some(BodyNode::EmailFooter(f)) => {
                assert!(f.unsubscribe_label.is_empty());
                assert!(f.unsubscribe_href.is_empty());
                assert!(!f.address_lines.is_empty());
            }
            other => panic!("expected footer, got {other:?}"),
        }
    }

    #[test]
    fn welcome_cleared_unsub_href_warns() {
        let mut t = Template::starter(StarterKind::Welcome, "welcome");
        for node in &mut t.body.nodes {
            if let BodyNode::EmailFooter(f) = node {
                f.unsubscribe_href.clear();
            }
        }
        let report = validate_template(&t);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(
            report.warnings.iter().any(|w| w.contains("unsubscribe")),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn welcome_uses_raleway() {
        let t = Template::starter(StarterKind::Welcome, "welcome");
        assert_eq!(t.head.fonts.len(), 1);
        assert_eq!(t.head.fonts[0].name, "Raleway");
        assert!(t.brand.font_family.contains("Raleway"));
        let n = Template::starter(StarterKind::Newsletter, "n");
        assert!(n.head.fonts.is_empty());
        assert_eq!(n.brand.font_family, SYSTEM_FONT);
    }

    #[test]
    fn starters_round_trip() {
        for kind in [
            StarterKind::Welcome,
            StarterKind::Newsletter,
            StarterKind::Promo,
            StarterKind::Transactional,
        ] {
            let t = Template::starter(kind, kind.as_str());
            let json = serde_json::to_string(&t).unwrap();
            let back: Template = serde_json::from_str(&json).unwrap();
            assert_eq!(t, back, "{}", kind.as_str());
        }
    }

    #[test]
    fn starter_node_shapes() {
        let w = Template::starter(StarterKind::Welcome, "w");
        assert!(matches!(w.body.nodes[0], BodyNode::EmailHeader(_)));
        assert!(matches!(w.body.nodes[1], BodyNode::EmailHero(_)));
        assert!(matches!(w.body.nodes[2], BodyNode::MjSection(_)));
        assert!(matches!(w.body.nodes[3], BodyNode::EmailCta(_)));
        assert!(matches!(w.body.nodes[4], BodyNode::EmailFooter(_)));
        if let BodyNode::MjSection(s) = &w.body.nodes[2] {
            assert_eq!(s.children.len(), 2);
        }

        let n = Template::starter(StarterKind::Newsletter, "n");
        assert_eq!(n.body.nodes.len(), 6);
        assert!(matches!(n.body.nodes[2], BodyNode::EmailArticle(_)));
        assert!(matches!(n.body.nodes[3], BodyNode::EmailArticle(_)));

        let p = Template::starter(StarterKind::Promo, "p");
        if let BodyNode::EmailHero(h) = &p.body.nodes[1] {
            assert!(h.heading.contains("30%"));
        }

        let tx = Template::starter(StarterKind::Transactional, "t");
        assert!(matches!(tx.body.nodes[1], BodyNode::MjSection(_)));
        assert_eq!(tx.body.nodes.len(), 3);
    }

    #[test]
    fn welcome_emit_has_font_and_no_include() {
        let t = Template::starter(StarterKind::Welcome, "welcome");
        let mjml = crate::emit::emit_mjml(&t, crate::emit::EmitMode::Export).unwrap();
        assert!(mjml.contains("mj-font"));
        assert!(mjml.contains("Raleway"));
        assert!(!mjml.contains("mj-include"));
        assert!(mjml.contains("mj-preview"));
        assert!(mjml.contains("mj-attributes"));
    }

    #[test]
    #[ignore = "requires official mjml CLI"]
    fn mjml_strict_compiles_welcome() {
        let dir = temp_dir().join("welcome");
        let json = init_template_dir(&dir, StarterKind::Welcome).unwrap();
        let t = storage::load_template(&json).unwrap();
        let mjml_path = dir.join("template.mjml");
        crate::emit::write_mjml(&t, &mjml_path, crate::emit::EmitMode::Export).unwrap();
        let bin = crate::mjml::discover_mjml(&dir).expect("mjml on PATH");
        let out = dir.join("template.html");
        crate::mjml::compile_one_shot_captured(&bin, &dir, &mjml_path, &out).unwrap();
        let html = fs::read_to_string(&out).unwrap();
        assert!(html.to_ascii_lowercase().contains("<!doctype html") || html.contains("<html"));
        assert!(!crate::preview::html_contains_wrapper_markers(&html));
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }
}
