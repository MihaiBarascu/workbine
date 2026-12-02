use std::collections::BTreeMap;

pub fn categories() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("ai", "AI in Practice"),
        ("automation", "Automation & Agents"),
        ("content", "Content & Monetization"),
        ("development", "Coding & Apps"),
        ("digital-products", "Digital Products"),
        ("ecommerce", "E-commerce"),
        ("freelancing", "Freelancing & Services"),
        ("marketing", "Marketing & Clients"),
        ("pricing-profit", "Pricing & Profit"),
        ("saas", "Products & SaaS"),
    ])
}

pub fn category_order() -> &'static [(&'static str, &'static str)] {
    &[
        ("ai", "AI in Practice"),
        ("automation", "Automation & Agents"),
        ("development", "Coding & Apps"),
        ("saas", "Products & SaaS"),
        ("marketing", "Marketing & Clients"),
        ("freelancing", "Freelancing & Services"),
        ("ecommerce", "E-commerce"),
        ("digital-products", "Digital Products"),
        ("content", "Content & Monetization"),
        ("pricing-profit", "Pricing & Profit"),
    ]
}

pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in input.chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

pub fn parse_tags(input: &str) -> Vec<String> {
    let mut seen = Vec::new();
    for part in input.split(',') {
        let s = slugify(part.trim());
        if !s.is_empty() && !seen.contains(&s) {
            seen.push(s);
        }
    }
    seen
}
