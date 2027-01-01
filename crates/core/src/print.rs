// SPDX-License-Identifier: GPL-3.0-only
//! Exact values as LaTeX for the display and as calculator text that the
//! parser reads back to the same value (for copying and continuing).

use crate::expr::{Arc, Expr, Trig, is_monomial, split_coefficient};
use crate::num::{Nat, Rational};
use crate::syntax::{
    Bracket, Constant, absolute, applied, bracketed, juxtaposed, letter_latex, letter_text, names_letter,
    reads_as_product,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Latex,
    Text,
}

pub fn latex(expr: &Expr) -> String {
    write(expr, Style::Latex)
}

pub fn text(expr: &Expr) -> String {
    write(expr, Style::Text)
}

const DIGITS_PER_LINE: usize = 30;

/// An integer too long for one line becomes right-aligned lines of 30 digits,
/// so its groups of three line up in columns instead of shrinking away.
pub fn integer_block(negative: bool, digits: &str) -> String {
    let sign = if negative { "-" } else { "" };
    if digits.len() <= DIGITS_PER_LINE {
        return format!("{sign}{}", grouped(digits));
    }
    let mut lines = Vec::new();
    let mut end = digits.len();
    while end > 0 {
        let start = end.saturating_sub(DIGITS_PER_LINE);
        lines.push(grouped_all(&digits[start..end]));
        end = start;
    }
    lines.reverse();
    lines[0].insert_str(0, sign);
    format!("\\begin{{array}}{{@{{}}r@{{}}}}{}\\end{{array}}", lines.join("\\\\"))
}

/// Long integers read better in groups of three: 1 606 938.
pub fn grouped(digits: &str) -> String {
    if digits.len() < 5 { digits.to_owned() } else { grouped_all(digits) }
}

fn grouped_all(digits: &str) -> String {
    let mut out = String::new();
    for (index, c) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push_str("\\,");
        }
        out.push(c);
    }
    out
}

fn integer(n: &Nat, style: Style) -> String {
    let digits = n.to_string();
    if style == Style::Latex { grouped(&digits) } else { digits }
}

fn rational(q: &Rational, style: Style) -> String {
    let sign = if q.is_negative() { "-" } else { "" };
    if q.is_integer() {
        return format!("{sign}{}", integer(q.numerator(), style));
    }
    match style {
        Style::Latex => {
            format!("{sign}\\frac{{{}}}{{{}}}", integer(q.numerator(), style), integer(q.denominator(), style))
        }
        Style::Text => format!("{sign}{}/{}", q.numerator(), q.denominator()),
    }
}

fn write(expr: &Expr, style: Style) -> String {
    match expr {
        Expr::Num(q) => rational(q, style),
        Expr::Const(Constant::Pi) => if style == Style::Latex { "\\pi" } else { "π" }.into(),
        Expr::Const(Constant::E) => "e".into(),
        Expr::Var(name) if style == Style::Latex => letter_latex(*name),
        Expr::Var(name) => letter_text(*name),
        Expr::Add(terms) => sum(terms, style),
        Expr::Mul(_) => product(expr, style),
        Expr::Pow(base, exponent) => match exponent.as_num().filter(|q| q.is_negative()) {
            Some(q) => product(&Expr::Mul(vec![Expr::Pow(base.clone(), Box::new(Expr::Num(q.clone())))]), style),
            None => power(base, exponent, style),
        },
        Expr::Trig(function, argument) => {
            let name = match function {
                Trig::Sin => "sin",
                Trig::Cos => "cos",
                Trig::Tan => "tan",
            };
            function_call(name, argument, style)
        }
        Expr::Arc(function, argument) => {
            let name = match function {
                Arc::Sin => "arcsin",
                Arc::Cos => "arccos",
                Arc::Tan => "arctan",
            };
            function_call(name, argument, style)
        }
        Expr::Ln(argument) => function_call("ln", argument, style),
        Expr::Abs(argument) => match style {
            Style::Latex => absolute(&write(argument, style)),
            Style::Text => format!("abs({})", write(argument, style)),
        },
        Expr::Log(base, argument) => {
            if base.as_num().is_some_and(|b| b.to_i64() == Some(10)) {
                return function_call("log", argument, style);
            }
            match style {
                Style::Latex => applied(&format!("\\log_{{{}}}", write(base, style)), &write(argument, style)),
                Style::Text => format!("log({};{})", write(argument, style), write(base, style)),
            }
        }
    }
}

/// What a sum of monomials is multiplied by to clear its common denominator,
/// negative when every term is, and the terms then left.
fn over_common(terms: &[Expr]) -> Option<(Rational, Vec<Expr>)> {
    // x + π/4 is a shifted angle, and (4x + π)/4 hides it.
    let shift = |term: &Expr| split_coefficient(term).1 == Expr::Const(Constant::Pi);
    if terms.iter().any(shift) && terms.iter().any(|t| t.has_unknowns() && split_coefficient(t).0.is_integer()) {
        return None;
    }
    // Other terms join only when they already share the denominator.
    let below = |term: &Expr| split_coefficient(term).0.denominator().clone();
    if !terms.iter().all(is_monomial) && terms.iter().any(|term| below(term) != below(&terms[0])) {
        return None;
    }
    let mut denominator = Nat::one();
    for term in terms {
        let d = split_coefficient(term).0.denominator().clone();
        let g = denominator.gcd(&d);
        denominator = denominator.mul(&d.divmod(&g).0);
    }
    if denominator.is_one() {
        return None;
    }
    let scale = Rational::integer(false, denominator.clone());
    let mut negative = terms.iter().all(|term| split_coefficient(term).0.is_negative());
    if terms.len() < 2 {
        negative = false;
    }
    let scale = if negative { scale.neg() } else { scale };
    let numerator: Vec<Expr> = terms
        .iter()
        .map(|term| {
            let (coefficient, rest) = split_coefficient(term);
            let c = coefficient.mul(&scale);
            if rest.as_num().is_some() {
                Expr::Num(c)
            } else if c.is_one() {
                rest
            } else {
                Expr::Mul(prepend(c, rest))
            }
        })
        .collect();
    Some((scale, numerator))
}

/// A sum of monomials over a common denominator: (√6 − √2)/4, (1 + π)/2.
fn common_fraction(terms: &[Expr], style: Style) -> Option<String> {
    let (scale, numerator) = over_common(terms)?;
    let denominator = scale.numerator();
    let top = sum_terms(&numerator, style);
    let sign = if scale.is_negative() { "-" } else { "" };
    Some(match style {
        Style::Latex => format!("{sign}\\frac{{{top}}}{{{}}}", integer(denominator, style)),
        Style::Text => format!("{sign}({top})/{denominator}"),
    })
}

fn prepend(coefficient: Rational, rest: Expr) -> Vec<Expr> {
    let mut factors = vec![Expr::Num(coefficient)];
    match rest {
        Expr::Mul(items) => factors.extend(items),
        other => factors.push(other),
    }
    factors
}

/// The total degree in the unknowns; other functions count after constants.
fn degree(term: &Expr) -> f64 {
    match term {
        Expr::Var(_) => 1.0,
        Expr::Mul(items) => items.iter().map(degree).sum(),
        Expr::Pow(base, exponent) => match exponent.as_num() {
            Some(q) => degree(base) * crate::poly::to_f64(q),
            None => 0.0,
        },
        Expr::Add(items) => items.iter().map(degree).fold(0.0, f64::max),
        _ => 0.0,
    }
}

fn sum(terms: &[Expr], style: Style) -> String {
    common_fraction(terms, style).unwrap_or_else(|| sum_terms(terms, style))
}

fn sum_terms(terms: &[Expr], style: Style) -> String {
    signed_terms(terms, style).concat()
}

/// A sum with every term on its own, never over one denominator.
pub fn separate_terms(expr: &Expr) -> (String, String) {
    match expr {
        Expr::Add(terms) => (sum_terms(terms, Style::Latex), sum_terms(terms, Style::Text)),
        other => (latex(other), text(other)),
    }
}

/// The terms of a sum as written, each with its sign. The rational part comes
/// first, as in 3 − 2√2, unless that would open with a minus sign that a
/// positive term can avoid: √2 − 1.
fn signed_terms(terms: &[Expr], style: Style) -> Vec<String> {
    let mut order: Vec<&Expr> = terms.iter().collect();
    // Polynomials read from the highest power down: x² + 2x + 1.
    if terms.iter().any(Expr::has_unknowns) {
        // Within one degree the first letter leads: a² + 2ab + b².
        let first = |term: &Expr| {
            let names = crate::algebra::unknowns(term);
            let lead = names.first().copied();
            (lead, lead.map_or(0, |v| crate::algebra::coefficients(term, v).map_or(0, |c| c.len())))
        };
        order.sort_by(|a, b| {
            let ((x, i), (y, j)) = (first(a), first(b));
            degree(b).total_cmp(&degree(a)).then(x.is_none().cmp(&y.is_none())).then(x.cmp(&y)).then(j.cmp(&i))
        });
    }
    if split_coefficient(order[0]).0.is_negative() {
        if let Some(index) = order.iter().position(|term| !split_coefficient(term).0.is_negative()) {
            let leading = order.remove(index);
            order.insert(0, leading);
        }
    }
    let mut pieces = Vec::with_capacity(order.len());
    for (index, term) in order.into_iter().enumerate() {
        pieces.push(signed_term(term, index == 0, style));
    }
    pieces
}

fn signed_term(term: &Expr, first: bool, style: Style) -> String {
    let (coefficient, rest) = split_coefficient(term);
    if coefficient.is_negative() {
        return format!("-{}", product_of(&coefficient.neg(), &rest, style));
    }
    format!("{}{}", if first { "" } else { "+" }, write(term, style))
}

/// About how many characters a LaTeX fragment shows.
pub fn visible_width(latex: &str) -> usize {
    let mut width = 0;
    let mut chars = latex.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let mut name = String::new();
                while let Some(&next) = chars.peek().filter(|n| n.is_ascii_alphabetic()) {
                    name.push(next);
                    chars.next();
                }
                width += usize::from(matches!(name.as_str(), "sqrt" | "pi" | "cdot") || names_letter(&name));
            }
            '{' | '}' | '^' | '_' | ',' | '!' => {}
            _ => width += 1,
        }
    }
    width
}

/// A matrix of one column. MathJax leaves an empty strip in a `bmatrix` of one column
/// inside an array without side margins, but not in this one.
pub fn column(rows: &str) -> String {
    format!("\\left[\\begin{{array}}{{@{{}}c@{{}}}}{rows}\\end{{array}}\\right]")
}

/// Pieces one after another, in several lines when they are too wide for one.
pub fn wrapped(pieces: Vec<String>, separator: &str) -> String {
    let mut lines: Vec<(String, usize)> = Vec::new();
    let last = pieces.len().saturating_sub(1);
    for (index, piece) in pieces.into_iter().enumerate() {
        let piece = if index < last { piece + separator } else { piece };
        let width = visible_width(&piece);
        match lines.last_mut() {
            Some((line, used)) if *used + width <= DIGITS_PER_LINE => {
                line.push_str(&piece);
                *used += width;
            }
            // {} keeps a leading operator binary, with its usual spacing.
            Some(_) => lines.push((format!("{{}}{piece}"), width)),
            None => lines.push((piece, width)),
        }
    }
    let lines: Vec<String> = lines.into_iter().map(|(line, _)| line).collect();
    if let [line] = &lines[..] {
        return line.clone();
    }
    let align = if separator.is_empty() { 'r' } else { 'l' };
    format!("\\begin{{array}}{{@{{}}{align}@{{}}}}{}\\end{{array}}", lines.join("\\\\"))
}

/// The terms of a sum in the order given, each with its sign, and the whole as text.
pub fn in_order(terms: &[Expr]) -> (Vec<String>, String) {
    let signed = |style: Style| -> Vec<String> {
        terms.iter().enumerate().map(|(index, term)| signed_term(term, index == 0, style)).collect()
    };
    (signed(Style::Latex), signed(Style::Text).concat())
}

/// The display form of an exact value. A sum too wide for one line breaks
/// between terms into right-aligned lines, each continuation opening with
/// its operator, so that every term stays readable.
pub fn display_latex(expr: &Expr) -> String {
    let single = latex(expr);
    let Expr::Add(terms) = expr else { return single };
    if visible_width(&single) <= DIGITS_PER_LINE || common_fraction(terms, Style::Latex).is_some() {
        return single;
    }
    wrapped(signed_terms(terms, Style::Latex), "")
}

fn product_of(coefficient: &Rational, rest: &Expr, style: Style) -> String {
    if rest.as_num().is_some_and(Rational::is_one) {
        return rational(coefficient, style);
    }
    let mut factors = vec![Expr::Num(coefficient.clone())];
    match rest {
        Expr::Mul(items) => factors.extend(items.iter().cloned()),
        other => factors.push(other.clone()),
    }
    product(&Expr::Mul(factors), style)
}

/// Joins factors, with an explicit operator only where juxtaposition would
/// merge digits: 2·3^π, but 2π√3.
fn join(parts: &[String], style: Style) -> String {
    let mut out = String::new();
    let last = parts.len().saturating_sub(1);
    let closed: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(index, part)| if index < last && style == Style::Latex { closed(part) } else { part.clone() })
        .collect();
    // Letters at the end of the text written so far.
    let mut run = String::new();
    for (index, part) in closed.iter().enumerate() {
        let name: String = part.chars().take_while(char::is_ascii_alphabetic).collect();
        let next = part[name.len()..].chars().next().or_else(|| closed.get(index + 1)?.chars().next());
        // a·b is ab, but p·i, x·sin(x) and t·an must not run together into other names.
        let merges = style == Style::Text
            && !run.is_empty()
            && !name.is_empty()
            && (name.len() > 1 || !reads_as_product(&format!("{run}{name}"), next));
        run = if name.len() != 1 || part.len() > 1 {
            String::new()
        } else if merges {
            name
        } else {
            run + &name
        };
        if merges {
            out.push('·');
        }
        let needs_operator = !out.is_empty() && part.starts_with(|c: char| c.is_ascii_digit());
        if needs_operator {
            out.push_str(if style == Style::Latex { "\\cdot " } else { "×" });
            out.push_str(part);
        } else if style == Style::Latex {
            out = juxtaposed(&out, part);
        } else {
            out.push_str(part);
        }
    }
    out
}

/// ln(2) for ln 2, which would take in what follows it.
fn closed(part: &str) -> String {
    let names = ["\\ln", "\\log", "\\sin", "\\cos", "\\tan", "\\arcsin", "\\arccos", "\\arctan"];
    let Some(name) = names.into_iter().find(|name| part.starts_with(name)) else { return part.to_owned() };
    let mut end = name.len();
    if part[end..].starts_with("^{") {
        end += part[end..].find('}').expect("the end of an exponent") + 1;
    }
    let argument = part[end..].trim_start();
    if argument.contains(['(', '|']) || part[end..].starts_with('_') {
        return part.to_owned();
    }
    applied(&part[..end], argument)
}

fn factor(expr: &Expr, style: Style) -> String {
    let written = write(expr, style);
    match expr {
        Expr::Add(_) => wrap(&written, style),
        _ => written,
    }
}

fn wrap(written: &str, style: Style) -> String {
    match style {
        Style::Latex => bracketed(written, Bracket::Round),
        Style::Text => format!("({written})"),
    }
}

fn product(expr: &Expr, style: Style) -> String {
    let Expr::Mul(factors) = expr else { unreachable!() };
    let mut coefficient = Rational::one();
    let mut numerator = Vec::new();
    let mut denominator = Vec::new();
    for item in factors {
        match item {
            Expr::Num(q) => coefficient = coefficient.mul(q),
            Expr::Pow(base, exponent) if exponent.as_num().is_some_and(Rational::is_negative) => {
                let positive = exponent.as_num().unwrap().neg();
                // 1/((1+e)/2) reads better as 2/(1+e).
                if let (true, Expr::Add(terms)) = (positive.is_one(), &**base)
                    && let Some((scale, top)) = over_common(terms)
                {
                    coefficient = coefficient.mul(&scale);
                    denominator.push(Expr::Add(top));
                    continue;
                }
                let shown = if positive.is_one() {
                    (**base).clone()
                } else {
                    Expr::Pow(base.clone(), Box::new(Expr::Num(positive)))
                };
                denominator.push(shown);
            }
            other => numerator.push(other.clone()),
        }
    }
    // Numbers, then letters, then functions: √2x, x·sin x.
    let rank = |item: &Expr| match item {
        item if !item.has_unknowns() => 0,
        Expr::Var(_) => 1,
        Expr::Pow(base, _) if matches!(**base, Expr::Var(_)) => 1,
        Expr::Add(_) | Expr::Pow(..) => 2,
        _ => 3,
    };
    // Letters among themselves go alphabetically: x²y, not yx².
    let letter = |item: &Expr| match item {
        Expr::Var(name) => Some(*name),
        Expr::Pow(base, _) => match **base {
            Expr::Var(name) => Some(name),
            _ => None,
        },
        _ => None,
    };
    numerator.sort_by_key(|item| (rank(item), letter(item)));
    denominator.sort_by_key(|item| (rank(item), letter(item)));
    let sign = if coefficient.is_negative() { "-" } else { "" };
    let lone_top = coefficient.numerator().is_one() && numerator.len() == 1;
    let lone_bottom = coefficient.denominator().is_one() && denominator.len() == 1;
    let fraction_bar = style == Style::Latex && (!denominator.is_empty() || !coefficient.denominator().is_one());
    // The bar of \frac already groups a lone sum: \frac{1}{1+π}, not \frac{1}{(1+π)}.
    let place = |item: &Expr, lone: bool| if lone && fraction_bar { write(item, style) } else { factor(item, style) };
    let mut top: Vec<String> = Vec::new();
    if !coefficient.numerator().is_one() || numerator.is_empty() {
        top.push(integer(coefficient.numerator(), style));
    }
    top.extend(numerator.iter().map(|item| place(item, lone_top)));
    let mut bottom: Vec<String> = Vec::new();
    if !coefficient.denominator().is_one() {
        bottom.push(integer(coefficient.denominator(), style));
    }
    bottom.extend(denominator.iter().map(|item| place(item, lone_bottom)));
    let top_text = join(&top, style);
    if bottom.is_empty() {
        return format!("{sign}{top_text}");
    }
    let bottom_text = join(&bottom, style);
    match style {
        Style::Latex => format!("{sign}\\frac{{{top_text}}}{{{bottom_text}}}"),
        Style::Text => {
            let wrapped = lone_bottom && matches!(denominator[0], Expr::Add(_));
            let product = denominator.first().is_some_and(|item| matches!(item, Expr::Mul(_)));
            let simple = wrapped || bottom.len() == 1 && !product && !bottom_text.contains(['/', '+', '-']);
            if simple { format!("{sign}{top_text}/{bottom_text}") } else { format!("{sign}{top_text}/({bottom_text})") }
        }
    }
}

fn power(base: &Expr, exponent: &Expr, style: Style) -> String {
    if let Some(q) = exponent.as_num() {
        // Only a factorisation keeps a first power: 2³·5.
        if q.is_one() {
            return write(base, style);
        }
        if q.numerator().is_one() && !q.is_negative() {
            let index = q.denominator().to_u64().unwrap_or(0);
            let radicand = write(base, style);
            return match (style, index) {
                (Style::Latex, 2) => format!("\\sqrt{{{radicand}}}"),
                (Style::Latex, _) => format!("\\sqrt[{index}]{{{radicand}}}"),
                (Style::Text, 2 | 3) => {
                    let symbol = if index == 2 { '√' } else { '∛' };
                    if matches!(base, Expr::Num(n) if n.is_integer() && !n.is_negative())
                        || matches!(base, Expr::Const(_) | Expr::Var(_))
                    {
                        format!("{symbol}{radicand}")
                    } else {
                        format!("{symbol}({radicand})")
                    }
                }
                (Style::Text, _) => format!("{}^(1/{index})", base_text(base)),
            };
        }
    }
    // sin²(x) rather than (sin(x))²
    if let (Style::Latex, Expr::Trig(..) | Expr::Ln(_), Expr::Num(q)) = (style, base, exponent) {
        if q.is_integer() && q.is_positive() {
            let written = write(base, style);
            let name = written[1..].find(|c: char| !c.is_ascii_alphabetic()).map_or(written.len(), |end| end + 1);
            return format!("{}^{{{}}}{}", &written[..name], integer(q.numerator(), style), &written[name..]);
        }
    }
    match style {
        Style::Latex => {
            let base_latex = shifted(base, style).unwrap_or_else(|| write(base, style));
            let base_latex = if needs_brackets(base) { bracketed(&base_latex, Bracket::Round) } else { base_latex };
            format!("{base_latex}^{{{}}}", write(exponent, style))
        }
        Style::Text => {
            let exponent_text = write(exponent, style);
            let simple = matches!(exponent, Expr::Num(q) if q.is_integer() && !q.is_negative())
                || matches!(exponent, Expr::Const(_) | Expr::Var(_));
            if simple {
                format!("{}^{exponent_text}", base_text(base))
            } else {
                format!("{}^({exponent_text})", base_text(base))
            }
        }
    }
}

/// x − 3/4 below a square, which shows the shift that (4x − 3)/4 hides.
fn shifted(base: &Expr, style: Style) -> Option<String> {
    let Expr::Add(terms) = base else { return None };
    let whole = |term: &&Expr| split_coefficient(term).0.is_integer();
    let plain = terms.iter().filter(|term| term.has_unknowns()).any(|term| whole(&term));
    plain.then(|| sum_terms(terms, style))
}

fn base_text(base: &Expr) -> String {
    let written = shifted(base, Style::Text).unwrap_or_else(|| text(base));
    if needs_brackets(base) { format!("({written})") } else { written }
}

fn needs_brackets(base: &Expr) -> bool {
    match base {
        Expr::Num(q) => q.is_negative() || !q.is_integer(),
        Expr::Const(_) | Expr::Var(_) => false,
        _ => true,
    }
}

fn function_call(name: &str, argument: &Expr, style: Style) -> String {
    let inner = write(argument, style);
    match style {
        Style::Text => format!("{name}({inner})"),
        Style::Latex => {
            let simple = matches!(argument, Expr::Num(q) if q.is_integer() && !q.is_negative())
                || matches!(argument, Expr::Const(_));
            // The bars already hold the argument: ln|x|.
            if matches!(argument, Expr::Abs(_)) {
                return format!("\\{name}{inner}");
            }
            if simple {
                let separator = if inner.starts_with('\\') { "" } else { " " };
                format!("\\{name}{separator}{inner}")
            } else {
                applied(&format!("\\{name}"), &inner)
            }
        }
    }
}
