//! Ordinary words, which aren't names by themselves.

/// Never a name on its own. Left out on purpose: words that are also names
/// somewhere (An, Do, Per, Than, To, Will, May…).
const PLAIN: &[&str] = &[
    "about", "above", "after", "all", "also", "and", "any", "at", "because", "been", "before",
    "below", "between", "both", "but", "did", "does", "each", "either", "every", "for", "from",
    "had", "has", "have", "how", "if", "into", "is", "it", "its", "more", "most", "neither", "not",
    "of", "only", "or", "other", "others", "otherwise", "our", "such", "that", "the", "their",
    "them", "then", "there", "these", "they", "this", "those", "under", "until", "upon", "us",
    "was", "we", "were", "what", "when", "where", "whether", "which", "while", "who", "with",
    "within", "without", "you", "your",
];

/// Words forms are made of.
const FORM: &[&str] = &[
    "additional", "adjusted", "adjustments", "allowed", "alternative", "amount", "amounts",
    "annual", "apply", "attach", "benefits", "business", "calendar", "caution", "check", "claim",
    "column", "complete", "copy", "credit", "credits", "deductible", "deduction", "deductions",
    "dependent", "dependents", "description", "diligence", "distribution", "distributions",
    "dividends", "due", "earned", "employee", "employer", "enter", "estimated", "exemption",
    "expenses", "federal", "filing", "foreign", "form", "forms", "gain", "gains", "gross",
    "household", "income", "individual", "individuals", "instructions", "interest", "itemized",
    "line", "lines", "local", "loss", "losses", "make", "married", "medical", "medicare",
    "minimum", "mortgage", "name", "names", "net", "nonrefundable", "note", "number", "ordinary",
    "page", "paid", "part", "payment", "payments", "penalty", "personal", "prepare", "property",
    "proprietor", "purpose", "qualified", "receipts", "refund", "refundable", "rental",
    "requirements", "retirement", "return", "sales", "schedule", "section", "security", "self",
    "separate", "separately", "sign", "signature", "social", "spouse", "standard", "statement",
    "suff", "supplemental", "tax", "taxable", "taxes", "taxpayer", "tip", "tips", "total",
    "voucher", "wages", "withheld", "withholding", "worksheet", "year", "yes",
];

/// "for", "other"
pub fn is_plain(word: &str) -> bool {
    PLAIN.binary_search(&bare(word).as_str()).is_ok()
}

/// The same, and "income", "part"
pub fn is_ordinary(word: &str) -> bool {
    let w = bare(word);
    PLAIN.binary_search(&w.as_str()).is_ok() || FORM.binary_search(&w.as_str()).is_ok()
}

fn bare(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// Words with letters, so that "8a" and "II" don't count.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == '/' || c == '-')
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() > 1)
        .filter(|w| !w.chars().all(|c| "IVX.,".contains(c)))
        .filter(|w| !w.chars().any(|c| c.is_ascii_digit()))
}

/// Nothing but such words (and there are some).
pub fn all_plain(text: &str) -> bool {
    let mut any = false;
    words(text).all(|w| {
        any = true;
        is_plain(w)
    }) && any
}

pub fn all_ordinary(text: &str) -> bool {
    let mut any = false;
    words(text).all(|w| {
        any = true;
        is_ordinary(w)
    }) && any
}

/// Printed text rather than a person's name.
pub fn reads_like_a_form(text: &str) -> bool {
    words(text).any(is_plain) || words(text).any(|w| FORM.binary_search(&bare(w).as_str()).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_sorted() {
        assert!(PLAIN.is_sorted() && FORM.is_sorted());
    }

    #[test]
    fn forms_and_names() {
        for t in ["For", "Other", "8a Other", "Part II Alternative Minimum", "How To Prepare Your"] {
            assert!(reads_like_a_form(t), "{t}");
        }
        assert!(all_ordinary("8a Other") && all_ordinary("1b Qualified dividends"));
        for t in ["Jordan Q Sample", "An Do", "Will May", "Grant Banks", "Vi To", "5B", "IL"] {
            assert!(!reads_like_a_form(t) && !all_ordinary(t), "{t}");
        }
        // Organizations may have them in their names.
        assert!(!all_ordinary("Toys for Harbor Kids") && !all_ordinary("Ledger Tax LLC"));
    }
}
