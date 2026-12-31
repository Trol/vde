use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [[f64; 3]; 3]);

impl Matrix {
    pub const fn diagonal([x, y, z]: [f64; 3]) -> Self {
        Self([[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]])
    }

    pub fn applied_to(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        self.0.map(|[a, b, c]| a * x + b * y + c * z)
    }

    pub fn inverse(&self) -> Option<Self> {
        let [[a, b, c], [d, e, f], [g, h, i]] = self.0;

        let determinant = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);

        if !determinant.is_normal() {
            return None;
        }

        let cofactors = [
            [e * i - f * h, c * h - b * i, b * f - c * e],
            [f * g - d * i, a * i - c * g, c * d - a * f],
            [d * h - e * g, b * g - a * h, a * e - b * d],
        ];

        Some(Self(
            cofactors.map(|row| row.map(|value| value / determinant)),
        ))
    }
}

impl Matrix {
    fn with(&self, other: &Self, both: impl Fn(f64, f64) -> f64) -> Self {
        Self(
            [0, 1, 2]
                .map(|row| [0, 1, 2].map(|column| both(self.0[row][column], other.0[row][column]))),
        )
    }
}

impl Mul for Matrix {
    type Output = Self;

    fn mul(self, right: Self) -> Self {
        let [x, y, z] = right.0;

        Self(
            self.0.map(|[a, b, c]| {
                [0, 1, 2].map(|column| a * x[column] + b * y[column] + c * z[column])
            }),
        )
    }
}

impl Add for Matrix {
    type Output = Self;

    fn add(self, right: Self) -> Self {
        self.with(&right, |one, other| one + other)
    }
}

impl Sub for Matrix {
    type Output = Self;

    fn sub(self, right: Self) -> Self {
        self.with(&right, |one, other| one - other)
    }
}
