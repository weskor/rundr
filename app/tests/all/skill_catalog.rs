//! The `show` skill's catalog section is `rundr_show::docs()`, word for word: what an agent reads in the skill and what `rundr show --catalog` prints must not drift apart.
//! `rundr-skills` and `rundr-show` are both `domain` and may not depend on each other, so the check lives here, in a crate above both.

const BEGIN: &str = "<!-- catalog:begin -->\n";
const END: &str = "<!-- catalog:end -->\n";

/// The text between the two marker lines of the embedded skill.
fn section(skill: &str) -> &str {
    let from = skill.find(BEGIN).expect("skills/show/SKILL.md has no `<!-- catalog:begin -->` line") + BEGIN.len();
    let len = skill[from..].find(END).expect("skills/show/SKILL.md has no `<!-- catalog:end -->` line");
    &skill[from..from + len]
}

#[test]
fn the_show_skills_catalog_is_what_show_catalog_prints() {
    let skill = rundr_skills::find("show").expect("the show skill is embedded");
    let (held, want) = (section(skill.text), rundr_show::docs());
    assert!(
        held == want,
        "skills/show/SKILL.md's catalog section differs from rundr_show::docs(). Renew it: replace everything between the two marker lines \
         (`{}` and `{}`, which stay) with exactly the text below, and rebuild.\n--- begin ---\n{want}--- end ---",
        BEGIN.trim_end(),
        END.trim_end()
    );
}
