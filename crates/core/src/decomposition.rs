// SPDX-License-Identifier: GPL-3.0-only
//! A matrix as a product of simpler ones: PA = LU, A = QR and A = PJP⁻¹.

use crate::EvaluationError;
use crate::algebra::{div, simplified, sub};
use crate::expr::{Expr, int, mul, neg};
use crate::matrix::{Matrix, cleared, tidy, vanishes};

type Result<T> = std::result::Result<T, EvaluationError>;

/// What is done to the rows below a pivot, and what they become.
pub type Elimination = Vec<(Vec<String>, Vec<Vec<Expr>>)>;

pub struct Triangular {
    /// The order of the rows, when some had to change places.
    pub order: Option<Matrix>,
    pub lower: Matrix,
    pub upper: Matrix,
    pub trail: Elimination,
}

/// Rows change places only when a pivot is zero, as is done by hand.
pub fn triangular(matrix: &Matrix) -> Result<Triangular> {
    if matrix.has_unknowns() {
        return Err(EvaluationError::NotSupported);
    }
    let height = matrix.rows.len();
    let mut rows = matrix.rows.clone();
    let mut order: Vec<usize> = (0..height).collect();
    let mut lower = Matrix::identity(height).rows;
    let mut trail = Vec::new();
    let mut top = 0;
    for column in 0..matrix.width() {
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
        if row != top {
            rows.swap(row, top);
            order.swap(row, top);
            let (above, below) = lower.split_at_mut(row);
            above[top][..top].swap_with_slice(&mut below[0][..top]);
            done.push(format!("R_{{{}}}\\leftrightarrow R_{{{}}}", top + 1, row + 1));
        }
        let lead = rows[top].clone();
        for (row, line) in rows.iter_mut().enumerate().skip(top + 1) {
            if line[column].is_zero() {
                continue;
            }
            let factor = simplified(&tidy(div(line[column].clone(), lead[column].clone())?)?);
            let size = crate::matrix::coefficient(&neg(factor.clone())?);
            let sign = if size.starts_with('-') { "" } else { "+" };
            done.push(format!("R_{{{0}}}{sign}{size}R_{{{1}}}\\to R_{{{0}}}", row + 1, top + 1));
            for (entry, above) in line.iter_mut().zip(&lead).skip(column) {
                *entry = tidy(sub(entry.clone(), mul(vec![factor.clone(), above.clone()])?)?)?;
            }
            line[column] = int(0);
            lower[row][top] = factor;
        }
        if !done.is_empty() {
            trail.push((done, rows.clone()));
        }
        top += 1;
        if top == height {
            break;
        }
    }
    let moved = order.iter().enumerate().any(|(i, from)| i != *from);
    let identity = Matrix::identity(height).rows;
    let order = moved.then(|| Matrix { rows: order.iter().map(|from| identity[*from].clone()).collect() });
    Ok(Triangular { order, lower: Matrix { rows: lower }, upper: Matrix { rows }, trail })
}

pub struct Orthogonal {
    pub q: Matrix,
    pub r: Matrix,
    pub straight: Vec<Straight>,
}

/// A column less its shares along the ones before it, not yet of length one.
pub struct Straight {
    pub from: usize,
    pub shares: Vec<Expr>,
    pub vector: Vec<Expr>,
    pub length: Expr,
}

fn row(vector: &[Expr]) -> Matrix {
    Matrix { rows: vec![vector.to_vec()] }
}

/// By Gram and Schmidt. A column that depends on those before it adds none to Q.
pub fn orthogonal(matrix: &Matrix) -> Result<Orthogonal> {
    if matrix.has_unknowns() {
        return Err(EvaluationError::NotSupported);
    }
    let columns = matrix.transposed().rows;
    let mut straight: Vec<Straight> = Vec::new();
    for (from, column) in columns.iter().enumerate() {
        let mut left = column.clone();
        let mut shares = Vec::new();
        for Straight { vector: other, .. } in &straight {
            // Against the column itself, not what is left of it: the same in exact numbers, and shorter.
            let share = div(row(column).dot(&row(other))?, row(other).dot(&row(other))?)?;
            for (entry, along) in left.iter_mut().zip(other) {
                *entry = tidy(sub(entry.clone(), mul(vec![share.clone(), along.clone()])?)?)?;
            }
            shares.push(simplified(&share));
        }
        let mut empty = true;
        for entry in &mut left {
            *entry = simplified(entry);
            if vanishes(entry)? {
                *entry = int(0);
            } else {
                empty = false;
            }
        }
        if !empty {
            let length = simplified(&row(&left).norm()?);
            straight.push(Straight { from, shares, vector: left, length });
        }
    }
    if straight.is_empty() {
        return Err(EvaluationError::Undefined);
    }
    let unit = |Straight { vector, length, .. }: &Straight| {
        vector.iter().map(|entry| Ok(simplified(&div(entry.clone(), length.clone())?))).collect::<Result<Vec<_>>>()
    };
    let units = straight.iter().map(unit).collect::<Result<Vec<_>>>()?;
    let share = |unit: &Vec<Expr>, column: &Vec<Expr>| -> Result<Expr> {
        let found = simplified(&row(unit).dot(&row(column))?);
        Ok(if vanishes(&found)? { int(0) } else { found })
    };
    let r = units.iter().map(|unit| columns.iter().map(|column| share(unit, column)).collect::<Result<_>>());
    let r = Matrix { rows: r.collect::<Result<_>>()? };
    Ok(Orthogonal { q: Matrix { rows: units }.transposed(), r, straight })
}

/// (A − λI)vₖ = vₖ₋₁, starting from an eigenvector v₁.
pub struct Chain {
    pub value: Expr,
    pub vectors: Vec<Vec<Expr>>,
}

pub fn chains(matrix: &Matrix) -> Result<Vec<Chain>> {
    let found = matrix.eigenvalues()?;
    if !found.others.is_empty() || found.found.iter().any(|one| !one.exact) {
        return Err(EvaluationError::NotSupported);
    }
    let side = matrix.width();
    let mut all = Vec::new();
    for one in found.found {
        let shifted = matrix.plus(&Matrix::identity(side).scaled(&neg(one.value.clone())?)?)?;
        // What each power sends to zero, until it stops growing.
        let mut kernels = vec![shifted.kernel()?];
        let mut power = shifted.clone();
        loop {
            power = power.times(&shifted)?;
            let next = power.kernel()?;
            if next.len() == kernels.last().map_or(0, Vec::len) {
                break;
            }
            kernels.push(next);
        }
        let mut chains: Vec<Vec<Vec<Expr>>> = Vec::new();
        for level in (0..kernels.len()).rev() {
            // Already spanned at this level: the smaller kernel and the longer chains.
            let mut spanned = if level > 0 { kernels[level - 1].clone() } else { Vec::new() };
            spanned.extend(chains.iter().map(|chain| chain[level].clone()));
            for vector in &kernels[level] {
                let mut wider = spanned.clone();
                wider.push(vector.clone());
                if (Matrix { rows: wider.clone() }).rank()? < wider.len() {
                    continue;
                }
                spanned = wider;
                let mut chain = vec![vector.clone()];
                for _ in 0..level {
                    let last = Matrix { rows: vec![chain[0].clone()] }.transposed();
                    let next = shifted.times(&last)?.entries().map(simplified).collect();
                    chain.insert(0, next);
                }
                chains.push(chain);
            }
        }
        all.extend(chains.into_iter().map(|vectors| Chain { value: one.value.clone(), vectors }));
    }
    if all.iter().map(|chain| chain.vectors.len()).sum::<usize>() != side {
        return Err(EvaluationError::NotSupported);
    }
    for chain in all.iter_mut().filter(|chain| chain.vectors.len() == 1) {
        chain.vectors[0] = cleared(chain.vectors[0].clone())?;
    }
    Ok(all)
}

/// P with the chains as columns, and J with ones above its diagonal.
pub fn jordan(chains: &[Chain]) -> (Matrix, Matrix) {
    let columns = chains.iter().flat_map(|chain| chain.vectors.clone()).collect();
    let p = Matrix { rows: columns }.transposed();
    let mut j = vec![vec![int(0); p.width()]; p.width()];
    let mut place = 0;
    for chain in chains {
        for k in 0..chain.vectors.len() {
            j[place][place] = chain.value.clone();
            if k > 0 {
                j[place - 1][place] = int(1);
            }
            place += 1;
        }
    }
    (p, Matrix { rows: j })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval;
    use crate::expr::add;

    fn of(rows: &[&[i64]]) -> Matrix {
        Matrix { rows: rows.iter().map(|row| row.iter().map(|n| int(*n)).collect()).collect() }
    }

    fn same(a: &Matrix, b: &Matrix) -> bool {
        let gap = |(a, b): (&Expr, &Expr)| add(vec![a.clone(), neg(b.clone()).unwrap()]).unwrap();
        a.entries().zip(b.entries()).all(|pair| eval::vanishes(&gap(pair)) == Some(true))
    }

    const CASES: &[&[&[i64]]] = &[
        &[&[2, 1], &[4, 5]],
        &[&[0, 1], &[2, 3]],
        &[&[1, 2, 3], &[2, 4, 7], &[3, 5, 3]],
        &[&[0, 0, 1], &[0, 2, 3], &[4, 5, 6]],
        &[&[1, 2], &[3, 4], &[5, 6]],
        &[&[1, 2, 3], &[4, 5, 6]],
        &[&[1, 2, 3], &[2, 4, 6], &[1, 1, 1]],
        &[&[1, 1, 0], &[1, 0, 1], &[0, 1, 1]],
        &[&[0, 0], &[0, 5]],
    ];

    #[test]
    fn products_give_the_matrix_back() {
        for case in CASES {
            let a = of(case);
            let Triangular { order, lower, upper, .. } = triangular(&a).unwrap();
            let moved = order.map_or(a.clone(), |p| p.times(&a).unwrap());
            assert!(same(&lower.times(&upper).unwrap(), &moved), "{case:?}");
            for (i, line) in upper.rows.iter().enumerate() {
                assert!(line.iter().take(i).all(Expr::is_zero), "{case:?}");
            }
            let Orthogonal { q, r, .. } = orthogonal(&a).unwrap();
            assert!(same(&q.times(&r).unwrap(), &a), "{case:?}");
            assert!(same(&q.transposed().times(&q).unwrap(), &Matrix::identity(q.width())), "{case:?}");
        }
    }

    #[test]
    fn jordan_forms() {
        let cases: &[(&[&[i64]], &[usize])] = &[
            (&[&[2, 1], &[0, 2]], &[2]),
            (&[&[3, 1], &[-1, 1]], &[2]),
            (&[&[5, 4, 2, 1], &[0, 1, -1, -1], &[-1, -1, 3, 0], &[1, 1, -1, 2]], &[2, 1, 1]),
            (&[&[0, 1, 0], &[0, 0, 1], &[0, 0, 0]], &[3]),
            (&[&[2, 0, 0], &[0, 2, 0], &[0, 0, 2]], &[1, 1, 1]),
            (&[&[1, 1, 1], &[0, 1, 0], &[0, 0, 1]], &[2, 1]),
            (&[&[1, 2], &[1, 1]], &[1, 1]),
        ];
        for (rows, sizes) in cases {
            let a = of(rows);
            let found = chains(&a).unwrap();
            let mut lengths: Vec<usize> = found.iter().map(|chain| chain.vectors.len()).collect();
            lengths.sort_by(|a, b| b.cmp(a));
            assert_eq!(&lengths, sizes, "{rows:?}");
            let (p, j) = jordan(&found);
            assert!(same(&a.times(&p).unwrap(), &p.times(&j).unwrap()), "{rows:?}");
            assert_eq!(p.rank().unwrap(), p.width());
        }
        assert!(chains(&of(&[&[0, -1], &[1, 0]])).is_err());
    }
}
