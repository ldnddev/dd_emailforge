//! Structure outline. Labels come from the template model.

use dd_emailforge::model::{
    BodyNode, ColumnChild, MjAccordion, MjCarousel, MjColumn, MjGroup, MjHero, MjNavbar, MjSection,
    MjSocial, MjWrapper, SectionChild, Template,
};

pub fn outline_lines(template: &Template) -> Vec<String> {
    let mut lines = vec!["HEAD".to_string(), "BRAND".to_string(), "BODY".to_string()];
    for node in &template.body.nodes {
        push_body(&mut lines, node, 1);
    }
    lines
}

fn push_body(lines: &mut Vec<String>, node: &BodyNode, depth: usize) {
    match node {
        BodyNode::MjSection(section) => push_section(lines, section, depth),
        BodyNode::MjWrapper(wrapper) => push_wrapper(lines, wrapper, depth),
        BodyNode::MjHero(hero) => push_hero(lines, hero, depth),
        BodyNode::EmailHeader(header) => push(
            lines,
            depth,
            &labeled("email-header", clip_excerpt(&header.logo_alt)),
        ),
        BodyNode::EmailHero(hero) => {
            let excerpt = clip_excerpt(&hero.heading).or_else(|| clip_excerpt(&hero.subheading));
            push(lines, depth, &labeled("email-hero", excerpt))
        }
        BodyNode::EmailCta(cta) => {
            let excerpt = clip_excerpt(&cta.button_label).or_else(|| clip_excerpt(&cta.heading));
            push(lines, depth, &labeled("email-cta", excerpt))
        }
        BodyNode::EmailArticle(article) => {
            let excerpt = clip_excerpt(&article.title).or_else(|| clip_excerpt(&article.copy));
            push(lines, depth, &labeled("email-article", excerpt))
        }
        BodyNode::EmailFooter(footer) => push(
            lines,
            depth,
            &labeled("email-footer", clip_excerpt(&footer.company_name)),
        ),
    }
}

fn push_section(lines: &mut Vec<String>, section: &MjSection, depth: usize) {
    push(lines, depth, &named("section", section.label.as_deref()));
    for child in &section.children {
        match child {
            SectionChild::MjColumn(column) => push_column(lines, column, depth + 1),
            SectionChild::MjGroup(group) => push_group(lines, group, depth + 1),
        }
    }
}

fn push_wrapper(lines: &mut Vec<String>, wrapper: &MjWrapper, depth: usize) {
    push(lines, depth, &named("wrapper", wrapper.label.as_deref()));
    for child in &wrapper.children {
        push_body(lines, child, depth + 1);
    }
}

fn push_hero(lines: &mut Vec<String>, hero: &MjHero, depth: usize) {
    push(lines, depth, "hero");
    for child in &hero.children {
        push_component(lines, child, depth + 1);
    }
}

fn push_group(lines: &mut Vec<String>, group: &MjGroup, depth: usize) {
    push(lines, depth, "group");
    for column in &group.children {
        push_column(lines, column, depth + 1);
    }
}

fn push_column(lines: &mut Vec<String>, column: &MjColumn, depth: usize) {
    let label = match column
        .width
        .as_deref()
        .map(str::trim)
        .filter(|width| !width.is_empty())
    {
        Some(width) => format!("column {width}"),
        None => "column".to_string(),
    };
    push(lines, depth, &label);
    for child in &column.components {
        push_component(lines, child, depth + 1);
    }
}

fn push_component(lines: &mut Vec<String>, child: &ColumnChild, depth: usize) {
    match child {
        ColumnChild::MjText(text) => push(
            lines,
            depth,
            &labeled("mj-text", clip_excerpt(&text.content)),
        ),
        ColumnChild::MjButton(button) => push(
            lines,
            depth,
            &labeled("mj-button", clip_excerpt(&button.content)),
        ),
        ColumnChild::MjImage(image) => {
            let excerpt =
                clip_excerpt(&image.alt).or_else(|| image.title.as_deref().and_then(clip_excerpt));
            push(lines, depth, &labeled("mj-image", excerpt))
        }
        ColumnChild::MjDivider(_) => push(lines, depth, "mj-divider"),
        ColumnChild::MjSpacer(_) => push(lines, depth, "mj-spacer"),
        ColumnChild::MjSocial(social) => push_social(lines, social, depth),
        ColumnChild::MjTable(table) => push(
            lines,
            depth,
            &labeled("mj-table", clip_excerpt(&table.content)),
        ),
        ColumnChild::MjNavbar(navbar) => push_navbar(lines, navbar, depth),
        ColumnChild::MjAccordion(accordion) => push_accordion(lines, accordion, depth),
        ColumnChild::MjCarousel(carousel) => push_carousel(lines, carousel, depth),
    }
}

fn push_social(lines: &mut Vec<String>, social: &MjSocial, depth: usize) {
    push(lines, depth, "mj-social");
    for element in &social.elements {
        push(lines, depth + 1, &format!("social {:?}", element.name));
    }
}

fn push_navbar(lines: &mut Vec<String>, navbar: &MjNavbar, depth: usize) {
    push(lines, depth, "mj-navbar");
    for link in &navbar.links {
        push(
            lines,
            depth + 1,
            &labeled("navbar-link", clip_excerpt(&link.content)),
        );
    }
}

fn push_accordion(lines: &mut Vec<String>, accordion: &MjAccordion, depth: usize) {
    push(lines, depth, "mj-accordion");
    for element in &accordion.elements {
        push(
            lines,
            depth + 1,
            &labeled("accordion-element", clip_excerpt(&element.title)),
        );
    }
}

fn push_carousel(lines: &mut Vec<String>, carousel: &MjCarousel, depth: usize) {
    push(lines, depth, "mj-carousel");
    for image in &carousel.images {
        let excerpt = clip_excerpt(&image.alt).or_else(|| clip_excerpt(&image.src));
        push(lines, depth + 1, &labeled("carousel-image", excerpt));
    }
}

fn named(kind: &str, label: Option<&str>) -> String {
    labeled(kind, label.and_then(clip_excerpt))
}

fn labeled(kind: &str, excerpt: Option<String>) -> String {
    match excerpt {
        Some(excerpt) => format!("{kind} {excerpt}"),
        None => kind.to_string(),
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

fn push(lines: &mut Vec<String>, depth: usize, label: &str) {
    lines.push(format!("{}{label}", "  ".repeat(depth)));
}

#[cfg(test)]
mod tests {
    use dd_emailforge::model::Template;
    use dd_emailforge::starters::StarterKind;

    use super::*;

    #[test]
    fn newsletter_outline_keeps_the_type_and_the_title() {
        let template = Template::starter(StarterKind::Newsletter, "Digest");
        let lines = outline_lines(&template);
        assert!(lines.iter().any(|line| line == "HEAD"));
        assert!(lines.iter().any(|line| line == "BRAND"));
        assert!(lines.iter().any(|line| line == "BODY"));
        assert!(
            lines
                .iter()
                .any(|line| line.contains("email-article") && line.contains("Story one")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("email-article") && line.contains("Story two")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("email-hero") && line.contains("This week")),
            "{lines:?}"
        );
    }
}
