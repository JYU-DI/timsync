use std::path::{Path, PathBuf};

use super::project_files::{ProjectFile, ProjectFileAPI};
use super::util::find_front_matter_simple;
use crate::processing::processors::FileProcessorType::{Markdown, StyleTheme, TaskPlugin};

#[test]
fn translated_task_keeps_its_compound_extension() {
    let source = PathBuf::from("week-1/quiz[en-US].task.yaml");
    let file = ProjectFile::try_from(source.clone()).unwrap();

    assert!(file.processor_type() == TaskPlugin);
    assert_eq!(file.lang_code(), Some("en-US"));
    assert_eq!(file.path(), Path::new("week-1/quiz.task.yaml"));

    let api: &dyn ProjectFileAPI = &file;
    assert_eq!(api.full_path(), source);
}

#[test]
fn untagged_files_select_their_processor_by_extension() {
    for (name, processor) in [
        ("notes.md", Markdown),
        ("notes.markdown", Markdown),
        ("theme.css", StyleTheme),
        ("theme.scss", StyleTheme),
        ("quiz.task.yml", TaskPlugin),
    ] {
        let source = Path::new("course[fi]").join(name);
        let file = ProjectFile::try_from(source.clone()).unwrap();

        assert!(file.processor_type() == processor, "{name}");
        assert_eq!(file.lang_code(), None);
        assert_eq!(file.path(), &source);
    }
}

#[test]
fn files_without_a_supported_extension_are_rejected() {
    for name in ["README", "settings.yaml", "quiz.yml"] {
        assert!(
            ProjectFile::try_from(PathBuf::from(name)).is_err(),
            "{name}"
        );
    }
}

#[test]
fn markdown_front_matter_uses_byte_offsets_and_preserves_the_body() {
    let contents = "\r\n---\r\ntitle: Päivä 1 – 例题\r\n---\r\n# Intro";
    let (start, end) = find_front_matter_simple(contents, "---", "---").unwrap();

    assert_eq!(&contents[start..end], "---\r\ntitle: Päivä 1 – 例题\r\n---");
    assert_eq!(&contents[end..], "\r\n# Intro");
}

#[test]
fn stylesheet_front_matter_stops_at_the_first_closing_comment() {
    let contents = "/*\nuid: theme\n*/\nbody {}\n/* another comment */";
    let (start, end) = find_front_matter_simple(contents, "/*", "*/").unwrap();

    assert_eq!(&contents[start..end], "/*\nuid: theme\n*/");
    assert_eq!(&contents[end..], "\nbody {}\n/* another comment */");
}

#[test]
fn markdown_requires_a_complete_header_before_the_body() {
    for contents in ["---\ntitle: Unclosed\n", "# Intro\n---\nText\n---\n"] {
        assert_eq!(find_front_matter_simple(contents, "---", "---"), None);
    }
}
