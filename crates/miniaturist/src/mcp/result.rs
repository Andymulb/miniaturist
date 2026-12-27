use base64::{Engine as _, prelude::BASE64_STANDARD};
use miniaturist_engine::Answer;
use rmcp::model::{CallToolResult, ContentBlock};

use super::pictures;

/// An agent gets no more pictures at once. It finds the others by their paths.
const MOST_PICTURES: usize = 6;

/// An answer as the result of a tool: its text and its pictures, each after its name and path. The data only say the same
/// for programs.
///
/// They aren't structured content either, because the agent might then see nothing else: Claude Code leaves out the text,
/// and Codex the pictures too.
pub fn of(answer: Answer) -> CallToolResult {
    let mut content = vec![ContentBlock::text(answer.text)];
    for (i, picture) in answer.pictures.iter().enumerate() {
        content.push(ContentBlock::text(format!("{}: {}", picture.name, picture.file.display())));
        if i < MOST_PICTURES {
            content.push(match pictures::for_agent(&picture.file) {
                Ok((bytes, kind)) => ContentBlock::image(BASE64_STANDARD.encode(bytes), kind),
                Err(e) => ContentBlock::text(format!("This picture can't be shown: {e}.")),
            });
        }
    }
    let mut result = CallToolResult::success(content);
    result.is_error = Some(answer.failed);
    result
}
