//! Descriptions of the built-in directives, their options and the roles,
//! in Markdown, for editors' completion menus and hover.

/// What the standard directive `name` does.
pub(crate) fn directive(name: &str) -> Option<&'static str> {
    Some(match name {
        "attention" => "An attention admonition: a notice that asks the reader to take care.",
        "caution" => "A caution admonition: warns the reader to proceed carefully.",
        "danger" => "A danger admonition: warns of a serious risk.",
        "error" => "An error admonition: describes something that went wrong.",
        "hint" => "A hint admonition: a helpful suggestion.",
        "important" => "An important admonition: information the reader should not miss.",
        "note" => "A note: an admonition set apart from the text.",
        "tip" => "A tip admonition: a useful piece of advice.",
        "warning" => "A warning admonition: alerts the reader to a possible problem.",
        "admonition" => {
            "An admonition with a title of your choice.\n\nThe argument is the title; the content is the body."
        }
        "sidebar" => {
            "A sidebar: related material set beside the main text.\n\nThe argument is its title."
        }
        "topic" => "A topic: a titled block of self-contained text.\n\nThe argument is its title.",
        "line-block" => "A line block: text whose line breaks are kept, as in verse or addresses.",
        "parsed-literal" => {
            "A literal block whose inline markup is still parsed (links, emphasis)."
        }
        "code" | "code-block" | "sourcecode" => {
            "A block of source code, highlighted.\n\nThe argument is the language."
        }
        "math" => "A block of mathematics, written in LaTeX.",
        "rubric" => "A rubric: an informal heading that is not a section.",
        "epigraph" => "An epigraph: a quotation at the start of a section or document.",
        "highlights" => "Highlights: a summary of the main points of a section.",
        "pull-quote" => "A pull quote: a short passage set apart to draw attention.",
        "compound" => "A compound paragraph: several blocks read as one paragraph.",
        "container" => "A generic container for its content.\n\nThe argument gives classes to add.",
        "image" => "An image.\n\nThe argument is its path or URL.",
        "figure" => {
            "A figure: an image with an optional caption and legend.\n\nThe argument is the image's path or URL; the content is the caption, then the legend."
        }
        "raw" => {
            "Content passed through untouched to the outputs of the given format.\n\nThe argument names the format (for example `html`)."
        }
        "include" => "Includes another file here.\n\nThe argument is the file's path.",
        "replace" => "The text a substitution stands for.\n\nUsed in a substitution definition.",
        "unicode" => {
            "Characters given by code (such as `U+2122`) for a substitution.\n\nUsed in a substitution definition."
        }
        "date" => "The current date, for a substitution.\n\nThe argument is a `strftime` format.",
        "class" => {
            "Adds classes to the next element, or to its content.\n\nThe argument lists the classes."
        }
        "rst-class" => "Adds classes to the next element, or to its content (an alias of `class`).",
        "role" => {
            "Defines a role based on another one.\n\nThe argument is the new name, with the base role in parentheses."
        }
        "default-role" => "Sets the role of text in backquotes with no role named.",
        "title" => "Sets the document's title.",
        "meta" => "Metadata for the page, as fields (such as `description` and `keywords`).",
        "contents" => {
            "A table of contents of the sections that follow.\n\nThe argument is its title."
        }
        "sectnum" | "section-numbering" => "Numbers the sections of the document.",
        "header" => "Content for the header of the page.",
        "footer" => "Content for the footer of the page.",
        "target-notes" => "Lists the document's external links as footnotes.",
        "restructuredtext-test-directive" => {
            "A directive for testing the parser: shows what it was given."
        }
        "table" => "A table with a title.\n\nThe argument is the title; the content is the table.",
        "csv-table" => {
            "A table from comma-separated values, in the content or a file.\n\nThe argument is its title."
        }
        "list-table" => {
            "A table written as a two-level bullet list: one item per row, one sub-item per cell.\n\nThe argument is its title."
        }
        _ => return None,
    })
}

/// What option `option` of the standard directive `directive` does.
pub(crate) fn option(directive: &str, option: &str) -> Option<&'static str> {
    let special = match (directive, option) {
        ("image" | "figure", "width") => Some("The image's width (a length or a percentage)."),
        ("image" | "figure", "align") => {
            Some("How the image is aligned: `left`, `center` or `right`.")
        }
        ("admonition", "class") => Some(
            "Classes to add to the element. The first is the admonition's kind: `tip` looks like a tip.",
        ),
        ("raw", "file") => Some("A file to read the content from."),
        ("raw", "url") => Some("A URL to read the content from."),
        ("raw", "encoding") => Some("The encoding of the file read."),
        ("csv-table", "file") => Some("A CSV file to read the data from."),
        ("csv-table", "url") => Some("A URL to read the CSV data from."),
        ("csv-table", "encoding") => Some("The encoding of the CSV file."),
        ("include", "encoding") => Some("The encoding of the included file."),
        ("contents", "depth") => Some("How many levels of sections to list."),
        ("sectnum" | "section-numbering", "depth") => {
            Some("How many levels of sections to number.")
        }
        _ => None,
    };
    if special.is_some() {
        return special;
    }
    Some(match option {
        "collapsible" => {
            "Lets the reader fold the admonition: `open` starts open, `closed` (or any other value, or none) closed."
        }
        "class" => "Classes to add to the element.",
        "name" => "A name to link to the element by.",
        "align" => "How the table is aligned: `left`, `center` or `right`.",
        "width" => "The table's width (a length or a percentage).",
        "widths" => "The relative widths of the columns, or `auto` or `grid`.",
        "alt" => "Text that stands for the image when it cannot be shown.",
        "height" => "The image's height (a length).",
        "scale" => "Scales the image by this percentage.",
        "target" => "Makes the image a link to this URL or reference.",
        "loading" => "When the image loads: `embed`, `link` or `lazy`.",
        "figclass" => "Classes to add to the figure.",
        "figname" => "A name to link to the figure by.",
        "figwidth" => "The figure's width (a length, a percentage or `image`).",
        "backlinks" => "Where section titles link back to: `entry`, `top` or `none`.",
        "local" => "Lists only the subsections of the section the directive is in.",
        "prefix" => "Text to put before each section number.",
        "suffix" => "Text to put after each section number.",
        "start" => "The number to start from.",
        "subtitle" => "A subtitle for the sidebar.",
        "number-lines" => "Numbers the lines, from the given number (1 by default).",
        "code" => "Includes the file as a code block, in the given language.",
        "literal" => "Includes the file as a literal block.",
        "parser" => "The parser to read the included file with (for example `markdown`).",
        "start-line" => "The first line to include (counted from 0).",
        "end-line" => "The line to stop before.",
        "start-after" => "Includes only the text after the first occurrence of this text.",
        "end-before" => "Includes only the text before the first occurrence of this text.",
        "tab-width" => "The number of spaces a tab stands for.",
        "delim" => "The character between values (`,` by default; `tab` or `space` also work).",
        "quote" => "The character that quotes values (`\"` by default).",
        "escape" => "The character that escapes the quote character.",
        "keepspace" => "Keeps whitespace after the delimiter.",
        "header" => "Header rows, as CSV, added before the data.",
        "header-rows" => "How many rows at the top are header rows.",
        "stub-columns" => "How many columns at the left are row headers.",
        "ltrim" => "Removes whitespace before the substitution.",
        "rtrim" => "Removes whitespace after the substitution.",
        "trim" => "Removes whitespace on both sides of the substitution.",
        "option" => "An option for testing.",
        _ => return None,
    })
}

/// What the standard role `name` does.
pub(crate) fn role(name: &str) -> Option<&'static str> {
    Some(match name {
        "abbreviation" | "ab" => "An abbreviation.",
        "acronym" | "ac" => "An acronym.",
        "code" => "Inline source code.",
        "emphasis" => "Emphasized text.",
        "literal" => "Literal text, shown as written.",
        "math" => "Inline mathematics, written in LaTeX.",
        "pep-reference" | "pep" => "A link to a Python Enhancement Proposal, by number.",
        "rfc-reference" | "rfc" => "A link to an RFC, by number.",
        "strong" => "Strongly emphasized text.",
        "subscript" | "sub" => "Subscript text.",
        "superscript" | "sup" => "Superscript text.",
        "title-reference" | "title" | "t" => "The title of a work, such as a book.",
        "raw" => "Inline content passed through untouched to one output format.",
        _ => return None,
    })
}
