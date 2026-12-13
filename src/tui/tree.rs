//! Structure tree: identity, build, expand, keyboard nav.
use std::collections::HashSet;

use super::App;
use super::toasts::ToastLevel;
use crate::model::{
    BodyNode, ColumnChild, MjAccordion, MjCarousel, MjColumn, MjGroup, MjHero, MjNavbar, MjSection,
    SectionChild, Template,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TreeId {
    Head,
    Brand,
    Body,
    Path(Vec<Step>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    BodyNode(usize),
    WrapperChild(usize),
    SectionChild(usize),
    GroupCol(usize),
    ColComp(usize),
    HeroChild(usize),
    NavbarLink(usize),
    AccordionEl(usize),
    CarouselImg(usize),
}

#[derive(Clone, Debug)]
pub struct TreeRow {
    pub id: TreeId,
    pub label: String,
    pub prefix: String,
    pub expandable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneFocus {
    Structure,
    Details,
}

pub fn master_detail_tree_width(area_width: u16) -> Option<u16> {
    if area_width < 48 {
        return None;
    }
    let preferred = ((area_width as f32) * 0.32) as u16;
    Some(preferred.max(24).min(area_width.saturating_sub(20)))
}

pub fn build_tree(template: Option<&Template>, collapsed: &HashSet<TreeId>) -> Vec<TreeRow> {
    let Some(t) = template else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    rows.push(TreeRow {
        id: TreeId::Head,
        label: "[HEAD] mj-head".into(),
        prefix: String::new(),
        expandable: false,
    });
    rows.push(TreeRow {
        id: TreeId::Brand,
        label: "[BRAND] brand".into(),
        prefix: String::new(),
        expandable: false,
    });
    let body_expandable = !t.body.nodes.is_empty();
    let body_expanded = body_expandable && !collapsed.contains(&TreeId::Body);
    rows.push(TreeRow {
        id: TreeId::Body,
        label: format!("[BODY] mj-body ({})", t.body.nodes.len()),
        prefix: String::new(),
        expandable: body_expandable,
    });
    if body_expanded {
        let n = t.body.nodes.len();
        for (i, node) in t.body.nodes.iter().enumerate() {
            push_body_node(
                &mut rows,
                node,
                vec![Step::BodyNode(i)],
                &[],
                i + 1 == n,
                i + 1,
                collapsed,
            );
        }
    }
    rows
}

fn push_body_node(
    rows: &mut Vec<TreeRow>,
    node: &BodyNode,
    path: Vec<Step>,
    ancestors_last: &[bool],
    is_last: bool,
    number: usize,
    collapsed: &HashSet<TreeId>,
) {
    let id = TreeId::Path(path.clone());
    match node {
        BodyNode::MjSection(s) => {
            let expandable = !s.children.is_empty();
            let expanded = expandable && !collapsed.contains(&id);
            rows.push(row(
                id.clone(),
                numbered_kind(number, "mj-section", s.label.as_deref()),
                ancestors_last,
                is_last,
                expandable,
            ));
            if expanded {
                let mut next = ancestors_last.to_vec();
                next.push(is_last);
                push_section_children(rows, s, &path, &next, collapsed);
            }
        }
        BodyNode::MjWrapper(w) => {
            let expandable = !w.children.is_empty();
            let expanded = expandable && !collapsed.contains(&id);
            rows.push(row(
                id.clone(),
                numbered_kind(number, "mj-wrapper", w.label.as_deref()),
                ancestors_last,
                is_last,
                expandable,
            ));
            if expanded {
                let mut next = ancestors_last.to_vec();
                next.push(is_last);
                let n = w.children.len();
                for (i, child) in w.children.iter().enumerate() {
                    let mut p = path.clone();
                    p.push(Step::WrapperChild(i));
                    push_body_node(rows, child, p, &next, i + 1 == n, i + 1, collapsed);
                }
            }
        }
        BodyNode::MjHero(h) => {
            let expandable = !h.children.is_empty();
            let expanded = expandable && !collapsed.contains(&id);
            rows.push(row(
                id.clone(),
                numbered_kind(number, "mj-hero", None),
                ancestors_last,
                is_last,
                expandable,
            ));
            if expanded {
                let mut next = ancestors_last.to_vec();
                next.push(is_last);
                push_hero_children(rows, h, &path, &next, collapsed);
            }
        }
        BodyNode::EmailHeader(h) => {
            rows.push(row(
                id,
                numbered_kind(number, "email-header", clip_excerpt(&h.logo_alt).as_deref()),
                ancestors_last,
                is_last,
                false,
            ));
        }
        BodyNode::EmailHero(h) => {
            let excerpt = clip_excerpt(&h.heading).or_else(|| clip_excerpt(&h.subheading));
            rows.push(row(
                id,
                numbered_kind(number, "email-hero", excerpt.as_deref()),
                ancestors_last,
                is_last,
                false,
            ));
        }
        BodyNode::EmailCta(c) => {
            let excerpt = clip_excerpt(&c.button_label).or_else(|| clip_excerpt(&c.heading));
            rows.push(row(
                id,
                numbered_kind(number, "email-cta", excerpt.as_deref()),
                ancestors_last,
                is_last,
                false,
            ));
        }
        BodyNode::EmailArticle(a) => {
            let excerpt = clip_excerpt(&a.title).or_else(|| clip_excerpt(&a.copy));
            rows.push(row(
                id,
                numbered_kind(number, "email-article", excerpt.as_deref()),
                ancestors_last,
                is_last,
                false,
            ));
        }
        BodyNode::EmailFooter(f) => {
            rows.push(row(
                id,
                numbered_kind(
                    number,
                    "email-footer",
                    clip_excerpt(&f.company_name).as_deref(),
                ),
                ancestors_last,
                is_last,
                false,
            ));
        }
    }
}

fn push_section_children(
    rows: &mut Vec<TreeRow>,
    s: &MjSection,
    path: &[Step],
    ancestors_last: &[bool],
    collapsed: &HashSet<TreeId>,
) {
    let n = s.children.len();
    for (i, child) in s.children.iter().enumerate() {
        let mut p = path.to_vec();
        p.push(Step::SectionChild(i));
        let last = i + 1 == n;
        match child {
            SectionChild::MjColumn(c) => {
                push_column(rows, c, p, ancestors_last, last, collapsed);
            }
            SectionChild::MjGroup(g) => {
                push_group(rows, g, p, ancestors_last, last, collapsed);
            }
        }
    }
}

fn push_group(
    rows: &mut Vec<TreeRow>,
    g: &MjGroup,
    path: Vec<Step>,
    ancestors_last: &[bool],
    is_last: bool,
    collapsed: &HashSet<TreeId>,
) {
    let id = TreeId::Path(path.clone());
    let expandable = !g.children.is_empty();
    let expanded = expandable && !collapsed.contains(&id);
    rows.push(row(
        id.clone(),
        "mj-group".into(),
        ancestors_last,
        is_last,
        expandable,
    ));
    if expanded {
        let mut next = ancestors_last.to_vec();
        next.push(is_last);
        let n = g.children.len();
        for (i, col) in g.children.iter().enumerate() {
            let mut p = path.clone();
            p.push(Step::GroupCol(i));
            push_column(rows, col, p, &next, i + 1 == n, collapsed);
        }
    }
}

fn push_column(
    rows: &mut Vec<TreeRow>,
    c: &MjColumn,
    path: Vec<Step>,
    ancestors_last: &[bool],
    is_last: bool,
    collapsed: &HashSet<TreeId>,
) {
    let id = TreeId::Path(path.clone());
    let expandable = !c.components.is_empty();
    let expanded = expandable && !collapsed.contains(&id);
    let label = match c.width.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(w) => format!("mj-column {w}"),
        None => "mj-column".into(),
    };
    rows.push(row(id.clone(), label, ancestors_last, is_last, expandable));
    if expanded {
        let mut next = ancestors_last.to_vec();
        next.push(is_last);
        let n = c.components.len();
        for (i, comp) in c.components.iter().enumerate() {
            let mut p = path.clone();
            p.push(Step::ColComp(i));
            push_column_child(rows, comp, p, &next, i + 1 == n, collapsed);
        }
    }
}

fn push_hero_children(
    rows: &mut Vec<TreeRow>,
    h: &MjHero,
    path: &[Step],
    ancestors_last: &[bool],
    collapsed: &HashSet<TreeId>,
) {
    let n = h.children.len();
    for (i, comp) in h.children.iter().enumerate() {
        let mut p = path.to_vec();
        p.push(Step::HeroChild(i));
        push_column_child(rows, comp, p, ancestors_last, i + 1 == n, collapsed);
    }
}

fn push_column_child(
    rows: &mut Vec<TreeRow>,
    c: &ColumnChild,
    path: Vec<Step>,
    ancestors_last: &[bool],
    is_last: bool,
    collapsed: &HashSet<TreeId>,
) {
    match c {
        ColumnChild::MjNavbar(n) => push_navbar(rows, n, path, ancestors_last, is_last, collapsed),
        ColumnChild::MjAccordion(a) => {
            push_accordion(rows, a, path, ancestors_last, is_last, collapsed)
        }
        ColumnChild::MjCarousel(car) => {
            push_carousel(rows, car, path, ancestors_last, is_last, collapsed)
        }
        other => rows.push(row(
            TreeId::Path(path),
            column_child_label(other),
            ancestors_last,
            is_last,
            false,
        )),
    }
}

fn push_navbar(
    rows: &mut Vec<TreeRow>,
    n: &MjNavbar,
    path: Vec<Step>,
    ancestors_last: &[bool],
    is_last: bool,
    collapsed: &HashSet<TreeId>,
) {
    let id = TreeId::Path(path.clone());
    let expandable = !n.links.is_empty();
    let expanded = expandable && !collapsed.contains(&id);
    rows.push(row(
        id,
        "mj-navbar".into(),
        ancestors_last,
        is_last,
        expandable,
    ));
    if expanded {
        let mut next = ancestors_last.to_vec();
        next.push(is_last);
        let count = n.links.len();
        for (i, link) in n.links.iter().enumerate() {
            let mut p = path.clone();
            p.push(Step::NavbarLink(i));
            rows.push(row(
                TreeId::Path(p),
                kind_with_excerpt("mj-navbar-link", clip_excerpt(&link.content)),
                &next,
                i + 1 == count,
                false,
            ));
        }
    }
}

fn push_accordion(
    rows: &mut Vec<TreeRow>,
    a: &MjAccordion,
    path: Vec<Step>,
    ancestors_last: &[bool],
    is_last: bool,
    collapsed: &HashSet<TreeId>,
) {
    let id = TreeId::Path(path.clone());
    let expandable = !a.elements.is_empty();
    let expanded = expandable && !collapsed.contains(&id);
    rows.push(row(
        id,
        "mj-accordion".into(),
        ancestors_last,
        is_last,
        expandable,
    ));
    if expanded {
        let mut next = ancestors_last.to_vec();
        next.push(is_last);
        let count = a.elements.len();
        for (i, element) in a.elements.iter().enumerate() {
            let mut p = path.clone();
            p.push(Step::AccordionEl(i));
            rows.push(row(
                TreeId::Path(p),
                kind_with_excerpt("mj-accordion-element", clip_excerpt(&element.title)),
                &next,
                i + 1 == count,
                false,
            ));
        }
    }
}

fn push_carousel(
    rows: &mut Vec<TreeRow>,
    c: &MjCarousel,
    path: Vec<Step>,
    ancestors_last: &[bool],
    is_last: bool,
    collapsed: &HashSet<TreeId>,
) {
    let id = TreeId::Path(path.clone());
    let expandable = !c.images.is_empty();
    let expanded = expandable && !collapsed.contains(&id);
    rows.push(row(
        id,
        "mj-carousel".into(),
        ancestors_last,
        is_last,
        expandable,
    ));
    if expanded {
        let mut next = ancestors_last.to_vec();
        next.push(is_last);
        let count = c.images.len();
        for (i, image) in c.images.iter().enumerate() {
            let mut p = path.clone();
            p.push(Step::CarouselImg(i));
            let excerpt = clip_excerpt(&image.alt).or_else(|| clip_excerpt(&image.src));
            rows.push(row(
                TreeId::Path(p),
                kind_with_excerpt("mj-carousel-image", excerpt),
                &next,
                i + 1 == count,
                false,
            ));
        }
    }
}

fn column_child_label(c: &ColumnChild) -> String {
    match c {
        ColumnChild::MjText(t) => kind_with_excerpt("mj-text", clip_excerpt(&t.content)),
        ColumnChild::MjButton(b) => kind_with_excerpt("mj-button", clip_excerpt(&b.content)),
        ColumnChild::MjImage(i) => {
            let excerpt =
                clip_excerpt(&i.alt).or_else(|| i.title.as_deref().and_then(clip_excerpt));
            kind_with_excerpt("mj-image", excerpt)
        }
        ColumnChild::MjDivider(_) => "mj-divider".into(),
        ColumnChild::MjSpacer(_) => "mj-spacer".into(),
        ColumnChild::MjSocial(_) => "mj-social".into(),
        ColumnChild::MjTable(t) => kind_with_excerpt("mj-table", clip_excerpt(&t.content)),
        ColumnChild::MjNavbar(_) => "mj-navbar".into(),
        ColumnChild::MjAccordion(_) => "mj-accordion".into(),
        ColumnChild::MjCarousel(_) => "mj-carousel".into(),
    }
}

const EXCERPT_CHARS: usize = 40;

fn clip_excerpt(raw: &str) -> Option<String> {
    let flat = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.is_empty() {
        return None;
    }
    if flat.chars().count() <= EXCERPT_CHARS {
        return Some(flat);
    }
    let mut out: String = flat.chars().take(EXCERPT_CHARS - 1).collect();
    out.push('…');
    Some(out)
}

fn kind_with_excerpt(kind: &str, excerpt: Option<String>) -> String {
    match excerpt {
        Some(excerpt) => format!("{kind}  {excerpt}"),
        None => kind.to_string(),
    }
}

fn numbered_kind(number: usize, kind: &str, label: Option<&str>) -> String {
    match label.map(str::trim).filter(|s| !s.is_empty()) {
        Some(l) => format!("{number}. {kind}  {l}"),
        None => format!("{number}. {kind}"),
    }
}

fn row(
    id: TreeId,
    label: String,
    ancestors_last: &[bool],
    is_last: bool,
    expandable: bool,
) -> TreeRow {
    let mut prefix = String::new();
    for &last in ancestors_last {
        prefix.push_str(if last { "   " } else { "│  " });
    }
    prefix.push_str(if is_last { "└─ " } else { "├─ " });
    TreeRow {
        id,
        label,
        prefix,
        expandable,
    }
}

pub fn selected_label(rows: &[TreeRow], selected: usize) -> String {
    rows.get(selected)
        .map(|r| r.label.clone())
        .unwrap_or_else(|| "—".into())
}

fn parent_id(id: &TreeId) -> Option<TreeId> {
    match id {
        TreeId::Path(p) if p.len() == 1 => Some(TreeId::Body),
        TreeId::Path(p) => {
            let mut n = p.clone();
            n.pop();
            Some(TreeId::Path(n))
        }
        _ => None,
    }
}

impl App {
    pub(in crate::tui) fn tree_rows(&self) -> Vec<TreeRow> {
        build_tree(self.template.as_ref(), &self.collapsed)
    }

    pub(in crate::tui) fn clamp_tree_selection(&mut self) {
        let n = self.tree_rows().len();
        if n == 0 {
            self.selected_row = 0;
        } else if self.selected_row >= n {
            self.selected_row = n - 1;
        }
    }

    pub(in crate::tui) fn tree_move(&mut self, delta: isize) {
        let n = self.tree_rows().len() as isize;
        if n == 0 {
            return;
        }
        let next = (self.selected_row as isize + delta).clamp(0, n - 1);
        self.selected_row = next as usize;
    }

    pub(in crate::tui) fn tree_home(&mut self) {
        self.selected_row = 0;
    }

    pub(in crate::tui) fn tree_end(&mut self) {
        let n = self.tree_rows().len();
        self.selected_row = n.saturating_sub(1);
    }

    pub(in crate::tui) fn tree_expand(&mut self) {
        let rows = self.tree_rows();
        let Some(row) = rows.get(self.selected_row) else {
            return;
        };
        if row.expandable {
            self.collapsed.remove(&row.id);
        }
    }

    pub(in crate::tui) fn tree_collapse(&mut self) {
        let rows = self.tree_rows();
        let Some(row) = rows.get(self.selected_row) else {
            return;
        };
        if row.expandable && !self.collapsed.contains(&row.id) {
            self.collapsed.insert(row.id.clone());
            return;
        }
        if let Some(parent) = parent_id(&row.id) {
            if let Some(idx) = rows.iter().position(|r| r.id == parent) {
                self.selected_row = idx;
            }
        }
    }

    pub(in crate::tui) fn tree_toggle_expand(&mut self) {
        let rows = self.tree_rows();
        let Some(row) = rows.get(self.selected_row) else {
            return;
        };
        if !row.expandable {
            return;
        }
        if !self.collapsed.remove(&row.id) {
            self.collapsed.insert(row.id.clone());
        }
    }

    pub(in crate::tui) fn tree_enter(&mut self) {
        if self.template.is_none() {
            self.push_toast(ToastLevel::Warning, super::EMPTY_TEMPLATE_HINT);
            return;
        }
        let rows = self.tree_rows();
        let Some(id) = rows.get(self.selected_row).map(|r| r.id.clone()) else {
            return;
        };
        self.open_form_edit(id, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        BodyNode, ColumnChild, EmailHeader, MjColumn, MjSection, MjText, MjWrapper, SectionChild,
        Template,
    };

    #[test]
    fn width_none_below_48() {
        assert!(master_detail_tree_width(47).is_none());
        let w = master_detail_tree_width(80).unwrap();
        assert!(w >= 24);
        assert!(w <= 60);
    }

    #[test]
    fn empty_template_has_no_rows() {
        let rows = build_tree(None, &HashSet::new());
        assert!(rows.is_empty());
    }

    #[test]
    fn body_children_listed_when_expanded() {
        let mut t = Template::minimal();
        t.body.nodes.push(BodyNode::EmailHeader(EmailHeader {
            logo_src: String::new(),
            logo_alt: String::new(),
            logo_href: None,
            logo_width: "160px".into(),
            background_color: None,
            extra: Default::default(),
        }));
        t.body.nodes.push(BodyNode::MjSection(MjSection {
            background_color: None,
            padding: None,
            full_width: false,
            children: vec![SectionChild::MjColumn(MjColumn {
                width: Some("100%".into()),
                background_color: None,
                padding: None,
                inner_background_color: None,
                components: vec![ColumnChild::MjText(MjText {
                    content: "Hi".into(),
                    align: None,
                    font_size: None,
                    font_family: None,
                    color: None,
                    padding: None,
                    ..Default::default()
                })],
                ..Default::default()
            })],
            ..Default::default()
        }));
        let rows = build_tree(Some(&t), &HashSet::new());
        let labels: Vec<_> = rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels.contains(&"[HEAD] mj-head"));
        assert!(labels.contains(&"[BRAND] brand"));
        assert!(labels.iter().any(|l| l.starts_with("[BODY]")));
        assert!(labels.contains(&"1. email-header"));
        assert!(labels.contains(&"2. mj-section"));
        assert!(labels.contains(&"mj-column 100%"));
        assert!(labels.contains(&"mj-text  Hi"));
    }

    #[test]
    fn collapsed_body_hides_children() {
        let mut t = Template::minimal();
        t.body.nodes.push(BodyNode::EmailHeader(EmailHeader {
            logo_src: String::new(),
            logo_alt: String::new(),
            logo_href: None,
            logo_width: "160px".into(),
            background_color: None,
            extra: Default::default(),
        }));
        let mut collapsed = HashSet::new();
        collapsed.insert(TreeId::Body);
        let rows = build_tree(Some(&t), &collapsed);
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn section_and_wrapper_labels_show_in_tree() {
        let mut t = Template::minimal();
        t.body.nodes.push(BodyNode::MjSection(MjSection {
            label: Some("hero".into()),
            ..Default::default()
        }));
        t.body.nodes.push(BodyNode::MjWrapper(MjWrapper {
            label: Some("footer".into()),
            ..Default::default()
        }));
        t.body.nodes.push(BodyNode::MjSection(MjSection::default()));
        let rows = build_tree(Some(&t), &HashSet::new());
        let labels: Vec<_> = rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels.contains(&"1. mj-section  hero"), "{labels:?}");
        assert!(labels.contains(&"2. mj-wrapper  footer"), "{labels:?}");
        assert!(labels.contains(&"3. mj-section"), "{labels:?}");
        assert!(!labels.contains(&"3. mj-section  "), "{labels:?}");
    }

    #[test]
    fn newsletter_articles_keep_the_type_and_a_title() {
        let template = Template::starter(crate::starters::StarterKind::Newsletter, "Digest");
        let rows = build_tree(Some(&template), &HashSet::new());
        let labels: Vec<_> = rows.iter().map(|r| r.label.clone()).collect();
        assert!(
            labels
                .iter()
                .any(|l| l.contains("email-article") && l.contains("Story one")),
            "{labels:?}"
        );
        assert!(
            labels
                .iter()
                .any(|l| l.contains("email-article") && l.contains("Story two")),
            "{labels:?}"
        );
        let story = rows
            .iter()
            .find(|r| r.label.contains("Story one"))
            .expect("story one");
        let details = crate::tui::details::details_lines(Some(&template), Some(story), 80);
        let joined = details.join("\n");
        assert!(joined.contains("email-article"), "{joined}");
        assert!(joined.contains("title:"), "{joined}");
    }

    #[test]
    fn long_text_excerpt_stays_with_the_type() {
        let mut t = Template::minimal();
        t.body.nodes.push(BodyNode::MjSection(MjSection {
            children: vec![SectionChild::MjColumn(MjColumn {
                components: vec![ColumnChild::MjText(MjText {
                    content: "one two three four five six seven eight nine ten eleven".into(),
                    ..Default::default()
                })],
                ..Default::default()
            })],
            ..Default::default()
        }));
        let rows = build_tree(Some(&t), &HashSet::new());
        let label = rows
            .iter()
            .find(|r| r.label.starts_with("mj-text"))
            .expect("text row")
            .label
            .clone();
        assert!(label.starts_with("mj-text  "), "{label}");
        assert!(label.ends_with('…'), "{label}");
        assert!(label.chars().count() < 60, "{label}");
    }
}
