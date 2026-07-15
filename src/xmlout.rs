//! A minimal XML element tree with pretty-printing, for building MusicXML.

pub struct El {
    name: &'static str,
    attrs: Vec<(&'static str, String)>,
    children: Vec<Node>,
    text: Option<String>,
}

pub enum Node {
    El(El),
}

impl El {
    pub fn new(name: &'static str) -> El {
        El { name, attrs: Vec::new(), children: Vec::new(), text: None }
    }

    pub fn attr(mut self, name: &'static str, value: impl Into<String>) -> El {
        self.attrs.push((name, value.into()));
        self
    }

    pub fn text(mut self, value: impl Into<String>) -> El {
        self.text = Some(value.into());
        self
    }

    pub fn child(mut self, child: El) -> El {
        self.children.push(Node::El(child));
        self
    }

    pub fn push(&mut self, child: El) {
        self.children.push(Node::El(child));
    }

    pub fn push_attr(&mut self, name: &'static str, value: impl Into<String>) {
        self.attrs.push((name, value.into()));
    }

    /// Leaf element with text content, e.g. `<duration>16</duration>`.
    pub fn leaf(name: &'static str, value: impl Into<String>) -> El {
        El::new(name).text(value)
    }

    pub fn has_children(&self) -> bool {
        !self.children.is_empty()
    }

    fn write(&self, out: &mut String, depth: usize) {
        let pad = "  ".repeat(depth);
        out.push_str(&pad);
        out.push('<');
        out.push_str(self.name);
        for (k, v) in &self.attrs {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            escape_into(v, out);
            out.push('"');
        }
        match (&self.text, self.children.is_empty()) {
            (None, true) => out.push_str("/>\n"),
            (Some(t), true) => {
                out.push('>');
                escape_into(t, out);
                out.push_str("</");
                out.push_str(self.name);
                out.push_str(">\n");
            }
            (_, false) => {
                out.push_str(">\n");
                if let Some(t) = &self.text {
                    out.push_str(&"  ".repeat(depth + 1));
                    escape_into(t, out);
                    out.push('\n');
                }
                for Node::El(child) in &self.children {
                    child.write(out, depth + 1);
                }
                out.push_str(&pad);
                out.push_str("</");
                out.push_str(self.name);
                out.push_str(">\n");
            }
        }
    }
}

fn escape_into(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

/// Render a complete MusicXML document with declaration and DOCTYPE.
pub fn render_document(root: &El) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \
         \"http://www.musicxml.org/dtds/partwise.dtd\">\n",
    );
    root.write(&mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_nested_and_escapes() {
        let el = El::new("note")
            .attr("color", "a<b")
            .child(El::leaf("step", "C"))
            .child(El::new("rest"));
        let mut out = String::new();
        el.write(&mut out, 0);
        assert_eq!(out, "<note color=\"a&lt;b\">\n  <step>C</step>\n  <rest/>\n</note>\n");
    }
}
