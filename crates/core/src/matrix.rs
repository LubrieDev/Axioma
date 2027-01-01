// SPDX-License-Identifier: GPL-3.0-only
//! Matrices with exact entries: arithmetic, inverse, determinant, rank, reduced
//! form and eigenvalues. Adapted from LMath's `matriz` and `propios`.

use crate::EvaluationError;
use crate::algebra::{div, expand, from_poly, simplified, sqrt, sub};
use crate::calculus::derivative;
use crate::complex::{self, Complex, Root};
use crate::eval;
use crate::expr::{Expr, add, int, lower, mul, neg};
use crate::num::{Nat, Rational};
use crate::poly::Poly;
use crate::solve::{Zeros, zeros};
use crate::syntax::{Function, Node, Operation};

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_SIDE: usize = 6;
const MAX_EXPONENT: u64 = 100;
const MAX_ENTRY_SIZE: usize = 300;
const MAX_ENTRY_DIGITS: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Matrix {
    pub rows: Vec<Vec<Expr>>,
}

/// Whether a piece of input stands for a matrix rather than a number.
pub fn is_matrix(node: &Node) -> bool {
    match node {
        Node::Matrix { .. } | Node::Transpose(_) => true,
        Node::Call { operation: Operation::Reduced | Operation::Cross | Operation::Gradient, .. } => true,
        Node::Group(a, _) | Node::Negate(a) | Node::Plus(a) | Node::Power(a, _) => is_matrix(a),
        Node::Add(a, b) | Node::Subtract(a, b) | Node::Multiply(a, b, _) | Node::Divide(a, b, _) => {
            is_matrix(a) || is_matrix(b)
        }
        _ => false,
    }
}

pub fn tidy(value: Expr) -> Result<Expr> {
    let value = if matches!(value, Expr::Num(_)) { value } else { expand(&value).unwrap_or(value) };
    let long = value.as_num().is_some_and(|q| q.digits() > MAX_ENTRY_DIGITS);
    if long || value.size() > MAX_ENTRY_SIZE { Err(EvaluationError::ResourceLimit) } else { Ok(value) }
}

pub fn vanishes(value: &Expr) -> Result<bool> {
    match value {
        Expr::Num(q) => Ok(q.is_zero()),
        _ if value.has_unknowns() => Ok(expand(value)?.is_zero()),
        _ => eval::vanishes(value).ok_or(EvaluationError::ResourceLimit),
    }
}

impl Matrix {
    pub fn identity(side: usize) -> Matrix {
        let row = |i: usize| (0..side).map(|j| int(i64::from(i == j))).collect();
        Matrix { rows: (0..side).map(row).collect() }
    }

    pub fn width(&self) -> usize {
        self.rows[0].len()
    }

    pub fn entries(&self) -> impl Iterator<Item = &Expr> {
        self.rows.iter().flatten()
    }

    fn side(&self) -> Result<usize> {
        if self.rows.len() == self.width() { Ok(self.width()) } else { Err(EvaluationError::Undefined) }
    }

    pub fn has_unknowns(&self) -> bool {
        self.entries().any(Expr::has_unknowns)
    }

    fn map(&self, change: impl Fn(&Expr) -> Result<Expr>) -> Result<Matrix> {
        let rows = self.rows.iter().map(|row| row.iter().map(&change).collect()).collect::<Result<_>>()?;
        Ok(Matrix { rows })
    }

    pub fn scaled(&self, factor: &Expr) -> Result<Matrix> {
        self.map(|entry| tidy(mul(vec![factor.clone(), entry.clone()])?))
    }

    pub fn transposed(&self) -> Matrix {
        let column = |j: usize| self.rows.iter().map(|row| row[j].clone()).collect();
        Matrix { rows: (0..self.width()).map(column).collect() }
    }

    pub fn plus(&self, other: &Matrix) -> Result<Matrix> {
        if self.rows.len() != other.rows.len() || self.width() != other.width() {
            return Err(EvaluationError::Undefined);
        }
        let row = |(a, b): (&Vec<Expr>, &Vec<Expr>)| {
            a.iter().zip(b).map(|(a, b)| tidy(add(vec![a.clone(), b.clone()])?)).collect::<Result<_>>()
        };
        Ok(Matrix { rows: self.rows.iter().zip(&other.rows).map(row).collect::<Result<_>>()? })
    }

    pub fn times(&self, other: &Matrix) -> Result<Matrix> {
        if self.width() != other.rows.len() {
            return Err(EvaluationError::Undefined);
        }
        let entry = |row: &Vec<Expr>, j: usize| {
            let each = row.iter().zip(&other.rows).map(|(a, line)| mul(vec![a.clone(), line[j].clone()]));
            tidy(add(each.collect::<Result<_>>()?)?)
        };
        let row = |row: &Vec<Expr>| (0..other.width()).map(|j| entry(row, j)).collect::<Result<_>>();
        Ok(Matrix { rows: self.rows.iter().map(row).collect::<Result<_>>()? })
    }

    pub fn without(&self, row: usize, column: usize) -> Matrix {
        let keep = |line: &Vec<Expr>| {
            line.iter().enumerate().filter(|(j, _)| *j != column).map(|(_, entry)| entry.clone()).collect()
        };
        Matrix { rows: self.rows.iter().enumerate().filter(|(i, _)| *i != row).map(|(_, line)| keep(line)).collect() }
    }

    pub fn determinant(&self) -> Result<Expr> {
        let side = self.side()?;
        if !self.has_unknowns() {
            return Ok(self.reduced()?.determinant);
        }
        // By minors, which never divides by something that could be zero.
        if side == 1 {
            return Ok(self.rows[0][0].clone());
        }
        let mut terms = Vec::new();
        for (j, entry) in self.rows[0].iter().enumerate().filter(|(_, entry)| !entry.is_zero()) {
            let sign = int(if j % 2 == 0 { 1 } else { -1 });
            terms.push(mul(vec![sign, entry.clone(), self.without(0, j).determinant()?])?);
        }
        tidy(add(terms)?)
    }

    /// The entries of a row or a column.
    fn vector(&self) -> Result<Vec<Expr>> {
        if self.rows.len() != 1 && self.width() != 1 {
            return Err(EvaluationError::Undefined);
        }
        Ok(self.entries().cloned().collect())
    }

    pub fn dot(&self, other: &Matrix) -> Result<Expr> {
        let (a, b) = (self.vector()?, other.vector()?);
        if a.len() != b.len() {
            return Err(EvaluationError::Undefined);
        }
        let each = a.into_iter().zip(b).map(|(a, b)| mul(vec![a, b]));
        tidy(add(each.collect::<Result<_>>()?)?)
    }

    /// Of two vectors of three entries, as a column.
    fn cross(&self, other: &Matrix) -> Result<Matrix> {
        let (a, b) = (self.vector()?, other.vector()?);
        if a.len() != 3 || b.len() != 3 {
            return Err(EvaluationError::Undefined);
        }
        let entry = |i: usize, j: usize| {
            let first = mul(vec![a[i].clone(), b[j].clone()])?;
            tidy(sub(first, mul(vec![a[j].clone(), b[i].clone()])?)?)
        };
        Ok(Matrix { rows: vec![vec![entry(1, 2)?], vec![entry(2, 0)?], vec![entry(0, 1)?]] })
    }

    pub fn norm(&self) -> Result<Expr> {
        let vector = Matrix { rows: vec![self.vector()?] };
        sqrt(vector.dot(&vector)?)
    }

    /// The eigenvectors as columns and their values, in the same order. `None`
    /// when there are too few of them.
    pub fn diagonalized(&self) -> Result<Option<(Matrix, Vec<Expr>)>> {
        let Eigenvalues { found, others } = self.eigenvalues()?;
        if !others.is_empty() || found.iter().any(|one| !one.exact) {
            return Err(EvaluationError::NotSupported);
        }
        let mut columns = Vec::new();
        let mut values = Vec::new();
        for one in found {
            for vector in one.vectors {
                columns.push(vector);
                values.push(one.value.clone());
            }
        }
        if columns.len() < self.width() {
            return Ok(None);
        }
        Ok(Some((Matrix { rows: columns }.transposed(), values)))
    }

    pub fn trace(&self) -> Result<Expr> {
        self.side()?;
        tidy(add(self.rows.iter().enumerate().map(|(i, row)| row[i].clone()).collect())?)
    }

    /// Gauss-Jordan elimination. Letters could hide a zero, so it needs numbers.
    fn reduced(&self) -> Result<Reduced> {
        self.reduce(None)
    }

    /// The elimination column by column: what is done to the rows, and what they become.
    pub fn reduction(&self) -> Result<Reduction> {
        let mut trail = Vec::new();
        self.reduce(Some(&mut trail))?;
        Ok(trail)
    }

    fn reduce(&self, mut trail: Option<&mut Reduction>) -> Result<Reduced> {
        if self.has_unknowns() {
            return Err(EvaluationError::NotSupported);
        }
        let mut rows = self.rows.clone();
        let mut pivots = Vec::new();
        let mut determinant = int(1);
        for column in 0..self.width() {
            let top = pivots.len();
            let mut found = None;
            for (row, line) in rows.iter_mut().enumerate().skip(top) {
                if vanishes(&line[column])? {
                    line[column] = int(0);
                } else if found.is_none() {
                    found = Some(row);
                }
            }
            let Some(row) = found else { continue };
            let mut done = Vec::new();
            let watched = trail.is_some();
            if row != top {
                rows.swap(row, top);
                done.push(format!("R_{{{}}}\\leftrightarrow R_{{{}}}", top + 1, row + 1));
                determinant = neg(determinant)?;
            }
            let pivot = rows[top][column].clone();
            determinant = tidy(mul(vec![determinant, pivot.clone()])?)?;
            if watched && pivot != int(1) {
                let share = div(int(1), pivot.clone())?;
                done.push(format!("{}R_{{{1}}}\\to R_{{{1}}}", coefficient(&share), top + 1));
            }
            for entry in &mut rows[top] {
                *entry = tidy(div(entry.clone(), pivot.clone())?)?;
            }
            let lead = rows[top].clone();
            for (row, line) in rows.iter_mut().enumerate() {
                if row == top || line[column].is_zero() {
                    continue;
                }
                let factor = line[column].clone();
                if watched {
                    let size = coefficient(&neg(factor.clone())?);
                    let sign = if size.starts_with('-') { "" } else { "+" };
                    done.push(format!("R_{{{0}}}{sign}{size}R_{{{1}}}\\to R_{{{0}}}", row + 1, top + 1));
                }
                for (entry, above) in line.iter_mut().zip(&lead) {
                    *entry = tidy(sub(entry.clone(), mul(vec![factor.clone(), above.clone()])?)?)?;
                }
            }
            pivots.push(column);
            if let Some(trail) = trail.as_deref_mut().filter(|_| !done.is_empty()) {
                trail.push((done, rows.clone()));
            }
        }
        if pivots.len() < self.rows.len() {
            determinant = int(0);
        }
        Ok(Reduced { matrix: Matrix { rows }, pivots, determinant })
    }

    pub fn rank(&self) -> Result<usize> {
        Ok(self.reduced()?.pivots.len())
    }

    /// The inverse, and its determinant when that has letters and so may be zero.
    fn inverse(&self) -> Result<(Matrix, Option<Expr>)> {
        let side = self.side()?;
        if !self.has_unknowns() {
            let mut rows = self.rows.clone();
            for (row, unit) in rows.iter_mut().zip(Matrix::identity(side).rows) {
                row.extend(unit);
            }
            let found = Matrix { rows }.reduced()?;
            if found.pivots != (0..side).collect::<Vec<_>>() {
                return Err(EvaluationError::Undefined);
            }
            let right = found.matrix.rows.into_iter().map(|row| row[side..].to_vec()).collect();
            return Ok((Matrix { rows: right }, None));
        }
        let determinant = self.determinant()?;
        if vanishes(&determinant)? {
            return Err(EvaluationError::Undefined);
        }
        let cofactor = |i: usize, j: usize| -> Result<Expr> {
            let minor = if side == 1 { int(1) } else { self.without(j, i).determinant()? };
            let signed = if (i + j) % 2 == 0 { minor } else { neg(minor)? };
            Ok(crate::algebra::simplified(&div(signed, determinant.clone())?))
        };
        let row = |i: usize| (0..side).map(|j| cofactor(i, j)).collect::<Result<_>>();
        let rows = (0..side).map(row).collect::<Result<_>>()?;
        Ok((Matrix { rows }, determinant.has_unknowns().then_some(determinant)))
    }

    /// The vectors that this matrix sends to zero.
    pub fn kernel(&self) -> Result<Vec<Vec<Expr>>> {
        let Reduced { matrix, pivots, .. } = self.reduced()?;
        let free = (0..self.width()).filter(|column| !pivots.contains(column));
        free.map(|column| {
            let mut vector = vec![int(0); self.width()];
            vector[column] = int(1);
            for (row, pivot) in pivots.iter().enumerate() {
                vector[*pivot] = neg(matrix.rows[row][column].clone())?;
            }
            cleared(vector)
        })
        .collect()
    }

    /// det(λ − A), by Faddeev and LeVerrier.
    pub fn characteristic(&self) -> Result<Poly> {
        let side = self.side()?;
        if self.entries().any(|entry| entry.as_num().is_none()) {
            return Err(EvaluationError::NotSupported);
        }
        let mut found = vec![Rational::one()];
        let mut step = Matrix::identity(side);
        for k in 1..=side {
            let product = self.times(&step)?;
            let trace = product.trace()?;
            let c = trace.as_num().ok_or(EvaluationError::NotSupported)?.mul(&Rational::fraction(-1, k as u64));
            step = product.plus(&Matrix::identity(side).scaled(&Expr::Num(c.clone()))?)?;
            found.push(c);
        }
        found.reverse();
        Ok(Poly::new(found))
    }

    pub fn eigenvalues(&self) -> Result<Eigenvalues> {
        let characteristic = self.characteristic()?;
        let unknown = Expr::Var('λ');
        let Some(Zeros::At(roots)) = zeros(&from_poly(&characteristic, &unknown)?, 'λ', 0) else {
            return Err(EvaluationError::ResourceLimit);
        };
        let mut found = Vec::new();
        for root in roots {
            let shifted =
                |value: &Expr| self.plus(&Matrix::identity(self.width()).scaled(&neg(value.clone())?)?)?.kernel();
            let vectors = if root.exact { shifted(&root.value).unwrap_or_default() } else { Vec::new() };
            found.push(Eigenvalue { value: root.value, exact: root.exact, vectors });
        }
        let size = |one: &Eigenvalue| crate::real::estimate(&one.value);
        found.sort_by(|a, b| size(b).total_cmp(&size(a)));
        // Every irreducible factor has as many different roots as its degree.
        let distinct: usize = characteristic.factor().1.iter().map(|(factor, _)| factor.degree()).sum();
        let mut others = Vec::new();
        if found.len() < distinct {
            let coefficients = characteristic.coefficients().iter();
            others = complex::roots(coefficients.map(|c| Complex::real(Expr::Num(c.clone()))).collect())?;
            others.retain(|root| !root.value.is_real());
        }
        Ok(Eigenvalues { found, others })
    }
}

struct Reduced {
    matrix: Matrix,
    pivots: Vec<usize>,
    determinant: Expr,
}

pub struct Eigenvalue {
    pub value: Expr,
    pub exact: bool,
    pub vectors: Vec<Vec<Expr>>,
}

pub struct Eigenvalues {
    pub found: Vec<Eigenvalue>,
    /// Those that are not real, without their vectors.
    pub others: Vec<Root>,
}

/// The same direction with whole numbers and without common factors.
pub fn cleared(vector: Vec<Expr>) -> Result<Vec<Expr>> {
    let Some(numbers) = vector.iter().map(Expr::as_num).collect::<Option<Vec<_>>>() else { return Ok(vector) };
    let (mut top, mut bottom) = (Nat::from_u64(0), Nat::one());
    for q in &numbers {
        top = top.gcd(q.numerator());
        let common = bottom.gcd(q.denominator());
        bottom = bottom.mul(&q.denominator().divmod(&common).0);
    }
    let negative = numbers.iter().find(|q| !q.is_zero()).is_some_and(|q| q.is_negative());
    let factor = Rational::new(negative, bottom, top);
    Ok(numbers.into_iter().map(|q| Expr::Num(q.mul(&factor))).collect())
}

/// A number before the name of a row.
pub fn coefficient(value: &Expr) -> String {
    let shown = crate::print::latex(value);
    match shown.as_str() {
        "1" => String::new(),
        "-1" => "-".into(),
        _ if matches!(value, Expr::Add(_)) => format!("\\left({shown}\\right)"),
        _ => shown,
    }
}

/// Row operations and the rows that they leave.
pub type Reduction = Vec<(Vec<String>, Vec<Vec<Expr>>)>;

/// A matrix worked out from the input.
#[derive(Clone, Debug)]
pub struct Worked {
    pub matrix: Matrix,
    /// Determinants with letters that must not be zero.
    pub not_zero: Vec<Expr>,
}

impl Worked {
    fn plain(matrix: Matrix) -> Worked {
        Worked { matrix, not_zero: Vec::new() }
    }

    fn then(self, change: impl FnOnce(&Matrix) -> Result<Matrix>) -> Result<Worked> {
        Ok(Worked { matrix: change(&self.matrix)?, not_zero: self.not_zero })
    }

    fn with(mut self, other: Worked, join: impl FnOnce(&Matrix, &Matrix) -> Result<Matrix>) -> Result<Worked> {
        let matrix = join(&self.matrix, &other.matrix)?;
        for condition in other.not_zero {
            if !self.not_zero.contains(&condition) {
                self.not_zero.push(condition);
            }
        }
        Ok(Worked { matrix, not_zero: self.not_zero })
    }

    fn raised(self, exponent: &Rational) -> Result<Worked> {
        let side = self.matrix.side()?;
        let times = exponent.numerator().to_u64().filter(|n| exponent.is_integer() && *n <= MAX_EXPONENT);
        let mut times = times.ok_or(EvaluationError::NotSupported)?;
        let Worked { matrix: mut base, mut not_zero } = self;
        if exponent.is_negative() {
            let (inverse, determinant) = base.inverse()?;
            not_zero.extend(determinant);
            base = inverse;
        }
        let mut found = Matrix::identity(side);
        while times > 0 {
            if times % 2 == 1 {
                found = found.times(&base)?;
            }
            times /= 2;
            if times > 0 {
                base = base.times(&base)?;
            }
        }
        Ok(Worked { matrix: found, not_zero })
    }
}

pub fn evaluate(node: &Node, degrees: bool) -> Result<Worked> {
    let go = |node: &Node| evaluate(node, degrees);
    let number = |node: &Node| lower(node, degrees);
    match node {
        Node::Matrix { rows, cells } => {
            let width = cells.len() / rows;
            if *rows > MAX_SIDE || width > MAX_SIDE {
                return Err(EvaluationError::ResourceLimit);
            }
            let entries = cells.iter().map(number).collect::<Result<Vec<_>>>()?;
            Ok(Worked::plain(Matrix { rows: entries.chunks(width).map(<[Expr]>::to_vec).collect() }))
        }
        Node::Group(inner, _) | Node::Plus(inner) => go(inner),
        Node::Transpose(inner) => go(inner)?.then(|a| Ok(a.transposed())),
        Node::Negate(inner) => go(inner)?.then(|a| a.scaled(&int(-1))),
        Node::Call { operation: Operation::Reduced, arguments, .. } => {
            go(&arguments[0])?.then(|a| Ok(a.reduced()?.matrix))
        }
        Node::Call { operation: Operation::Gradient, arguments, .. } => gradient(arguments, degrees).map(Worked::plain),
        Node::Call { operation: Operation::Cross, arguments, .. } => {
            go(&arguments[0])?.with(go(&arguments[1])?, Matrix::cross)
        }
        Node::Add(a, b) | Node::Subtract(a, b) if is_matrix(a) && is_matrix(b) => {
            let b = go(b)?;
            let b = if matches!(node, Node::Subtract(..)) { b.then(|b| b.scaled(&int(-1)))? } else { b };
            go(a)?.with(b, Matrix::plus)
        }
        Node::Multiply(a, b, _) => match (is_matrix(a), is_matrix(b)) {
            (true, true) => go(a)?.with(go(b)?, Matrix::times),
            (true, false) => go(a)?.then(|m| m.scaled(&number(b)?)),
            _ => go(b)?.then(|m| m.scaled(&number(a)?)),
        },
        Node::Divide(a, b, _) if !is_matrix(b) => {
            let factor = div(int(1), number(b)?)?;
            go(a)?.then(|m| m.scaled(&factor))
        }
        Node::Power(base, exponent) if !is_matrix(exponent) => {
            let exponent = number(exponent)?;
            go(base)?.raised(exponent.as_num().ok_or(EvaluationError::NotSupported)?)
        }
        // A number has no sum with a matrix, nor a matrix a quotient by another.
        _ => Err(EvaluationError::Undefined),
    }
}

/// The derivative by each letter of the first argument, or by those named after it.
pub fn partials(arguments: &[Node], degrees: bool) -> Result<Vec<(char, Expr)>> {
    let body = lower(&arguments[0], degrees)?;
    let letters = match &arguments[1..] {
        [] => arguments[0].free_variables(),
        named => named
            .iter()
            .map(|node| match node.ungrouped() {
                Node::Variable(name) => Ok(*name),
                _ => Err(EvaluationError::NotSupported),
            })
            .collect::<Result<_>>()?,
    };
    if letters.is_empty() || letters.len() > MAX_SIDE {
        return Err(EvaluationError::NotSupported);
    }
    letters.into_iter().map(|v| Ok((v, simplified(&derivative(&body, v)?)))).collect()
}

fn gradient(arguments: &[Node], degrees: bool) -> Result<Matrix> {
    Ok(Matrix { rows: partials(arguments, degrees)?.into_iter().map(|(_, slope)| vec![slope]).collect() })
}

/// `|A|` is the determinant when A is a matrix.
pub fn bars(node: &Node, degrees: bool) -> Option<Result<Expr>> {
    match node {
        Node::Apply(Function::Abs, inside) if is_matrix(inside) => {
            Some(evaluate(inside, degrees).and_then(|worked| worked.matrix.determinant()))
        }
        _ => None,
    }
}
