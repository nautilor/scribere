//! Tiny LaTeX-to-Unicode renderer for `$...$` math: Greek letters, operators, relations,
//! super/subscripts, `\frac`, `\sqrt`, `\text`. Not a typesetter, but plain text in the preview.

const SYMBOLS: &[(&str, &str)] = &[
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("varepsilon", "ε"),
    ("zeta", "ζ"), ("eta", "η"), ("theta", "θ"), ("vartheta", "ϑ"), ("iota", "ι"), ("kappa", "κ"),
    ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"), ("xi", "ξ"), ("pi", "π"), ("rho", "ρ"), ("sigma", "σ"),
    ("tau", "τ"), ("upsilon", "υ"), ("phi", "φ"), ("varphi", "φ"), ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"),
    ("Gamma", "Γ"), ("Delta", "Δ"), ("Theta", "Θ"), ("Lambda", "Λ"), ("Xi", "Ξ"), ("Pi", "Π"),
    ("Sigma", "Σ"), ("Phi", "Φ"), ("Psi", "Ψ"), ("Omega", "Ω"),
    ("times", "×"), ("cdot", "·"), ("div", "÷"), ("pm", "±"), ("mp", "∓"), ("ast", "∗"), ("star", "⋆"),
    ("circ", "∘"), ("bullet", "•"), ("oplus", "⊕"), ("otimes", "⊗"),
    ("leq", "≤"), ("le", "≤"), ("geq", "≥"), ("ge", "≥"), ("neq", "≠"), ("ne", "≠"), ("approx", "≈"),
    ("equiv", "≡"), ("sim", "∼"), ("simeq", "≃"), ("propto", "∝"), ("ll", "≪"), ("gg", "≫"),
    ("in", "∈"), ("notin", "∉"), ("ni", "∋"), ("subset", "⊂"), ("supset", "⊃"), ("subseteq", "⊆"),
    ("supseteq", "⊇"), ("cup", "∪"), ("cap", "∩"), ("emptyset", "∅"), ("setminus", "∖"),
    ("forall", "∀"), ("exists", "∃"), ("nexists", "∄"), ("neg", "¬"), ("land", "∧"), ("lor", "∨"),
    ("to", "→"), ("rightarrow", "→"), ("leftarrow", "←"), ("leftrightarrow", "↔"), ("Rightarrow", "⇒"),
    ("Leftarrow", "⇐"), ("Leftrightarrow", "⇔"), ("implies", "⟹"), ("iff", "⟺"), ("mapsto", "↦"),
    ("uparrow", "↑"), ("downarrow", "↓"),
    ("infty", "∞"), ("partial", "∂"), ("nabla", "∇"), ("sum", "∑"), ("prod", "∏"), ("int", "∫"),
    ("oint", "∮"), ("sqrt", "√"), ("angle", "∠"), ("degree", "°"), ("prime", "′"), ("hbar", "ħ"),
    ("ell", "ℓ"), ("Re", "ℜ"), ("Im", "ℑ"), ("aleph", "ℵ"), ("mathbb{R}", "ℝ"), ("mathbb{N}", "ℕ"),
    ("mathbb{Z}", "ℤ"), ("mathbb{Q}", "ℚ"), ("mathbb{C}", "ℂ"),
    ("ldots", "…"), ("cdots", "⋯"), ("dots", "…"), ("vdots", "⋮"), ("ddots", "⋱"),
    ("lim", "lim"), ("log", "log"), ("ln", "ln"), ("sin", "sin"), ("cos", "cos"), ("tan", "tan"),
    ("exp", "exp"), ("max", "max"), ("min", "min"), ("det", "det"), ("gcd", "gcd"),
    ("langle", "⟨"), ("rangle", "⟩"), ("lfloor", "⌊"), ("rfloor", "⌋"), ("lceil", "⌈"), ("rceil", "⌉"),
    ("quad", "  "), ("qquad", "    "), (",", " "), (";", " "), ("!", ""), ("{", "{"), ("}", "}"),
    ("left", ""), ("right", ""), ("big", ""), ("Big", ""),
];

fn sup(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰', '1' => '¹', '2' => '²', '3' => '³', '4' => '⁴', '5' => '⁵', '6' => '⁶', '7' => '⁷',
        '8' => '⁸', '9' => '⁹', '+' => '⁺', '-' | '−' => '⁻', '=' => '⁼', '(' => '⁽', ')' => '⁾',
        'n' => 'ⁿ', 'i' => 'ⁱ', 'x' => 'ˣ', 'y' => 'ʸ', 'a' => 'ᵃ', 'b' => 'ᵇ', 'c' => 'ᶜ', 'd' => 'ᵈ',
        'e' => 'ᵉ', 'k' => 'ᵏ', 'm' => 'ᵐ', 'p' => 'ᵖ', 't' => 'ᵗ', 'T' => 'ᵀ',
        _ => return None,
    })
}

fn sub(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀', '1' => '₁', '2' => '₂', '3' => '₃', '4' => '₄', '5' => '₅', '6' => '₆', '7' => '₇',
        '8' => '₈', '9' => '₉', '+' => '₊', '-' | '−' => '₋', '=' => '₌', '(' => '₍', ')' => '₎',
        'a' => 'ₐ', 'e' => 'ₑ', 'i' => 'ᵢ', 'j' => 'ⱼ', 'k' => 'ₖ', 'n' => 'ₙ', 'm' => 'ₘ', 'o' => 'ₒ',
        'p' => 'ₚ', 'r' => 'ᵣ', 's' => 'ₛ', 't' => 'ₜ', 'x' => 'ₓ',
        _ => return None,
    })
}

/// Read one argument: `{...}` group or a single token (char or `\command`).
fn arg(chars: &[char], i: &mut usize) -> String {
    while chars.get(*i) == Some(&' ') {
        *i += 1;
    }
    match chars.get(*i) {
        Some('{') => {
            let (mut depth, start) = (0, *i + 1);
            while *i < chars.len() {
                match chars[*i] {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                *i += 1;
            }
            let end = (*i).min(chars.len());
            *i += 1;
            chars[start.min(end)..end].iter().collect()
        }
        Some('\\') => {
            let start = *i;
            *i += 1;
            while chars.get(*i).is_some_and(|c| c.is_ascii_alphabetic()) {
                *i += 1;
            }
            chars[start..*i].iter().collect()
        }
        Some(c) => {
            *i += 1;
            c.to_string()
        }
        None => String::new(),
    }
}

fn script(s: &str, map: fn(char) -> Option<char>, marker: char) -> String {
    let rendered = render(s);
    let converted: Option<String> = rendered.chars().map(map).collect();
    match converted {
        Some(c) => c,
        None if rendered.chars().count() <= 1 => format!("{marker}{rendered}"),
        None => format!("{marker}({rendered})"),
    }
}

/// Convert a LaTeX math fragment to Unicode text.
pub fn render(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        match c {
            '\\' => {
                let start = i;
                while chars.get(i).is_some_and(|c| c.is_ascii_alphabetic()) {
                    i += 1;
                }
                if i == start {
                    // `\,` `\;` `\{` ...
                    if let Some(&n) = chars.get(i) {
                        i += 1;
                        let key = n.to_string();
                        out.push_str(SYMBOLS.iter().find(|(k, _)| *k == key).map_or(&key[..], |(_, v)| v));
                    }
                    continue;
                }
                let name: String = chars[start..i].iter().collect();
                match name.as_str() {
                    "frac" | "dfrac" | "tfrac" => {
                        let (a, b) = (arg(&chars, &mut i), arg(&chars, &mut i));
                        let (a, b) = (render(&a), render(&b));
                        let wrap = |s: String| if s.chars().count() > 1 && !s.chars().all(|c| c.is_alphanumeric()) { format!("({s})") } else { s };
                        out.push_str(&format!("{}⁄{}", wrap(a), wrap(b)));
                    }
                    "sqrt" => {
                        let a = render(&arg(&chars, &mut i));
                        if a.chars().count() > 1 {
                            out.push_str(&format!("√({a})"));
                        } else {
                            out.push_str(&format!("√{a}"));
                        }
                    }
                    "text" | "mathrm" | "mathbf" | "mathit" | "operatorname" | "textbf" | "mathcal" => {
                        out.push_str(&arg(&chars, &mut i));
                    }
                    "mathbb" => {
                        let a = arg(&chars, &mut i);
                        let key = format!("mathbb{{{a}}}");
                        out.push_str(SYMBOLS.iter().find(|(k, _)| *k == key).map_or(&a[..], |(_, v)| v));
                    }
                    "overline" | "bar" => out.push_str(&format!("{}\u{305}", render(&arg(&chars, &mut i)))),
                    "vec" => out.push_str(&format!("{}\u{20D7}", render(&arg(&chars, &mut i)))),
                    "hat" => out.push_str(&format!("{}\u{302}", render(&arg(&chars, &mut i)))),
                    _ => match SYMBOLS.iter().find(|(k, _)| *k == name) {
                        Some((_, v)) => {
                            out.push_str(v);
                            // keep named functions apart from what follows (`\sin x`)
                            if v.chars().all(|c| c.is_ascii_alphabetic()) {
                                out.push(' ');
                            }
                        }
                        None => out.push_str(&format!("\\{name}")),
                    },
                }
            }
            '^' => {
                let a = arg(&chars, &mut i);
                out.push_str(&script(&a, sup, '^'));
            }
            '_' => {
                let a = arg(&chars, &mut i);
                out.push_str(&script(&a, sub, '_'));
            }
            '{' | '}' => {}
            '~' => out.push(' '),
            '-' => out.push('−'),
            _ => out.push(c),
        }
    }
    out
}
