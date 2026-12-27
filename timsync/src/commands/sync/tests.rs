use std::fs;
use std::path::PathBuf;

use anyhow::Result;
use indicatif::MultiProgress;

use super::{Project, SyncPipeline};
use crate::processing::prepared_document::PreparedDocument;

struct TestDir(PathBuf);

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn local_project(files: &[(&str, &str)]) -> Result<(TestDir, Project)> {
    let path = std::env::temp_dir().join(format!("timsync-{}", nanoid::nanoid!()));
    fs::create_dir(&path)?;
    let dir = TestDir(path);
    fs::create_dir(dir.0.join(".timsync"))?;
    fs::write(
        dir.0.join(".timsync/config.toml"),
        r#"[targets.test]
host = "https://example.invalid"
folder_root = "docs"
username = ""
password = ""
"#,
    )?;
    for (name, source) in files {
        fs::write(dir.0.join(name), source)?;
    }
    let project = Project::resolve_from_directory(&dir.0)?;
    Ok((dir, project))
}

// Exercise collection and rendering locally, without creating a TIM client.
fn render(
    name: &str,
    source: &str,
    language: Option<&str>,
) -> Result<(String, String, PreparedDocument)> {
    let (_dir, project) = local_project(&[(name, source), ("_notes.txt", "Notes")])?;
    let mut pipeline = SyncPipeline::new(&project, "test", language, MultiProgress::new())?;
    pipeline.collect_tim_documents()?;
    let docs = pipeline.get_tim_documents();
    pipeline.update_project_context(&docs)?;
    let doc = docs
        .iter()
        .find(|doc| doc.get_local_file_path().is_some())
        .unwrap_or_else(|| panic!("did not collect {name}"));
    Ok((doc.title.into(), doc.path.into(), doc.render_contents()?))
}

#[test]
fn html_and_markdown_cannot_silently_replace_each_other() -> Result<()> {
    let (_dir, project) = local_project(&[("Page.md", "Markdown"), ("Page.html", "<p>HTML</p>")])?;
    let mut pipeline = SyncPipeline::new(&project, "test", None, MultiProgress::new())?;
    let error = pipeline.collect_tim_documents().unwrap_err();
    assert!(error.to_string().contains("Page.md"), "{error:#}");
    assert!(error.to_string().contains("Page.html"), "{error:#}");
    Ok(())
}

#[test]
fn html_and_markdown_can_share_a_name_with_distinct_tim_paths() -> Result<()> {
    let (_dir, project) = local_project(&[
        ("Page.md", "Markdown"),
        ("Page.html", "<!--\ntim_path: other\n-->\n<p>HTML</p>"),
    ])?;
    let mut pipeline = SyncPipeline::new(&project, "test", None, MultiProgress::new())?;
    pipeline.collect_tim_documents()?;
    let docs = pipeline.get_tim_documents();
    pipeline.update_project_context(&docs)?;
    let page = docs.iter().find(|doc| doc.path == "page").unwrap();
    let other = docs.iter().find(|doc| doc.path == "other").unwrap();
    assert_eq!(page.render_contents()?.markdown, "Markdown");
    assert_eq!(other.render_contents()?.markdown, "\n<p>HTML</p>");
    Ok(())
}

#[test]
fn html_front_matter_and_body() -> Result<()> {
    let source = "<!--\r\ntitle: Hei\r\ntim_path: guide/test\r\nfoo: 1\r\nbar: 2\r\n-->\r\n\r\n\
                  <p>Foo: {{foo}} + {{bar}}.</p>\r\n<!-- body -->\r\n<a href=\"page.html\">Next</a>";
    let (title, path, body) = render("Page[fi].html", source, Some("fi"))?;
    assert_eq!(title, "Hei");
    assert_eq!(path, "guide/test");
    assert_eq!(
        body.markdown,
        "\r\n\r\n<p>Foo: 1 + 2.</p>\r\n<!-- body -->\r\n<a href=\"page.html\">Next</a>"
    );
    assert!(body.upload_files.is_empty());
    Ok(())
}

#[test]
fn html_uses_explicit_link_and_file_helpers() -> Result<()> {
    let source = r#"<!--
uid: intro
-->
<a href="{{url_for "intro"}}">Intro</a>
<a href="{{file "_notes.txt"}}">Notes</a>
[literal](_notes.txt)"#;
    let (_, _, body) = render("Page.htm", source, None)?;
    assert_eq!(body.upload_files.len(), 1);
    let (local, name) = body.upload_files.iter().next().unwrap();
    assert!(local.ends_with("_notes.txt"));
    assert_eq!(body.markdown, format!(
        "\n<a href=\"/view/docs/page\">Intro</a>\n<a href=\"/files/docs/page/{name}\">Notes</a>\n[literal](_notes.txt)"
    ));
    Ok(())
}

#[test]
fn markdown_still_resolves_relative_links() -> Result<()> {
    let source = "---\nfoo: 1\n---\n{{foo}} [Notes](_notes.txt)";
    let (_, _, body) = render("Page.md", source, Some("fi"))?;
    assert_eq!(body.upload_files.len(), 1);
    let name = body.upload_files.values().next().unwrap();
    assert_eq!(
        body.markdown,
        format!("\n1 [Notes](/files/docs/page/fi/{name})")
    );
    Ok(())
}

#[test]
fn html_preserves_ordinary_comments_and_plain_content() -> Result<()> {
    for source in [
        "<p>No header</p>\n",
        "<!-- header -->\n<p>Body</p>\n<!--\nother\n-->",
        "<!--\nA regular comment\n-->\n<p>Body</p>",
        "<!--\n[work in progress\n-->\n<p>Body</p>",
        "<!--\n[Docs](https://example.invalid)\n-->\n<p>Body</p>",
        "<!doctype html>\n<!--\ntitle: retained\n-->\n<p>Öinen</p>\n",
        "<!--\n-->\n<p>Body</p>",
        "<!--\nfoo: bar\n--><p>Body</p>",
        "<!--\nfoo: unclosed\n<p>Body</p>",
    ] {
        let (title, path, body) = render("Page.html", source, None)?;
        assert_eq!(title, "Page");
        assert_eq!(path, "page");
        assert_eq!(body.markdown, source);
    }
    Ok(())
}

#[test]
fn html_reports_invalid_metadata_with_the_file_name() {
    let error = render("bad.html", "<!--\ntitle: [\n-->\n<p>Body</p>", None)
        .err()
        .expect("invalid YAML should fail");
    assert!(error.to_string().contains("bad.html"), "{error:#}");
}
