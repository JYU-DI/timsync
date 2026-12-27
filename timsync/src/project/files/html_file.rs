use std::path::PathBuf;

use anyhow::Result;
use lazy_init::Lazy;

use crate::processing::processors::FileProcessorType;
use crate::project::files::project_files::ProjectFileAPI;
use crate::project::files::util::{find_front_matter_simple, get_or_read_file_contents};

pub struct HtmlFile {
    path: PathBuf,
    lang_code: Option<String>,
    contents: Lazy<Result<String>>,
    front_matter_position: Lazy<Option<(usize, usize)>>,
}

impl HtmlFile {
    pub fn new(path: PathBuf, lang_code: Option<String>) -> Self {
        Self {
            path,
            lang_code,
            contents: Lazy::new(),
            front_matter_position: Lazy::new(),
        }
    }
}

impl ProjectFileAPI for HtmlFile {
    fn path(&self) -> &PathBuf {
        &self.path
    }

    fn lang_code(&self) -> Option<&str> {
        self.lang_code.as_deref()
    }

    fn contents(&self) -> Result<&str> {
        let api: &dyn ProjectFileAPI = self;
        get_or_read_file_contents(api.full_path(), &self.contents)
    }

    fn front_matter_pos(&self) -> Option<(usize, usize)> {
        *self.front_matter_position.get_or_create(|| {
            let contents = self.contents().ok()?;
            let (start, end) = find_front_matter_simple(contents, "<!--", "-->")?;
            let (opening, rest) = contents[start..end].split_once('\n')?;
            let (metadata, closing) = rest.rsplit_once('\n')?;
            if opening.trim_end() != "<!--" || closing != "-->" || metadata.contains("-->") {
                return None;
            }
            // A leading comment may just be prose. If it looks like a YAML mapping
            // but is malformed, let the document processor report the source path.
            let is_front_matter = match serde_yaml::from_str::<serde_yaml::Value>(metadata) {
                Ok(value) => value.is_mapping(),
                Err(_) => metadata.lines().any(|line| {
                    line.split_once(':').is_some_and(|(_, value)| {
                        value.is_empty() || value.starts_with(char::is_whitespace)
                    })
                }),
            };
            is_front_matter.then_some((start, end))
        })
    }

    fn processor_type(&self) -> FileProcessorType {
        // Share document settings and Handlebars rendering. Markdown link rewriting
        // is reserved for ProjectFile::Markdown.
        FileProcessorType::Markdown
    }
}
