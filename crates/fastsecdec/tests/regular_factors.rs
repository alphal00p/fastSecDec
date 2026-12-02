//! The `regular` factor role: a strictly positive, possibly nonpolynomial factor
//! that is substituted and evaluated but never enters the endpoint geometry.
use fastsecdec::{
    generation::{GeneratedIntegral, GenerationError, GenerationMode, GenerationOptions, generate},
    kernel::ProgramRecipe,
    parametric::{
        FactorRole, FactorSemantics, ParametricDomain, ParametricError, ParametricIntegrand,
        ParametricTerm, PolynomialFactor,
    },
};
use std::ops::ControlFlow;
use symbolica::{
    atom::{Atom, Symbol},
    parse, symbol,
};

fn integrand(
    parameters: Vec<Symbol>,
    domain: ParametricDomain,
    powers: Vec<Atom>,
    factors: Vec<PolynomialFactor>,
) -> Result<ParametricIntegrand, ParametricError> {
    ParametricIntegrand::new(
        parameters,
        symbol!("eps"),
        domain,
        vec![ParametricTerm::new(Atom::one(), powers, factors)],
    )
}
fn sqrt_one_plus_x(role: FactorRole) -> PolynomialFactor {
    PolynomialFactor::new(parse!("(1+x)^(1/2)"), Atom::one(), role)
}
fn invalid(result: Result<ParametricIntegrand, ParametricError>) -> String {
    match result {
        Err(ParametricError::Invalid(message)) => message,
        other => panic!("expected an invalid integrand, got {other:?}"),
    }
}

#[test]
fn regular_factors_are_admitted_without_polynomial_support() {
    let admitted = integrand(
        vec![symbol!("x")],
        ParametricDomain::UnitCube,
        vec![parse!("-1+eps")],
        vec![
            sqrt_one_plus_x(FactorRole::Regular),
            PolynomialFactor::new(
                parse!("(2+x^2)^(1/3)"),
                parse!("-1+2*eps"),
                FactorRole::Regular,
            ),
        ],
    )
    .unwrap();
    assert!(admitted.has_regular_factors());
    assert_eq!(admitted.terms()[0].factors()[0].role(), FactorRole::Regular);
    // The same square root is still not a singularity polynomial.
    assert!(
        integrand(
            vec![symbol!("x")],
            ParametricDomain::UnitCube,
            vec![parse!("-1+eps")],
            vec![sqrt_one_plus_x(FactorRole::Singularity)],
        )
        .is_err()
    );
    let regular = |polynomial: Atom, domain| {
        integrand(
            vec![symbol!("x")],
            domain,
            vec![parse!("-1+eps")],
            vec![PolynomialFactor::new(
                polynomial,
                Atom::one(),
                FactorRole::Regular,
            )],
        )
    };
    assert_eq!(
        invalid(regular(
            parse!("(1+eps*x)^(1/2)"),
            ParametricDomain::UnitCube
        )),
        "regular factors must be regulator independent"
    );
    assert_eq!(
        invalid(regular(
            parse!("(1+x)^(1/2)-(1+x)^(1/2)"),
            ParametricDomain::UnitCube
        )),
        "a regular factor cannot vanish identically"
    );
    assert_eq!(
        invalid(regular(
            parse!("(1+x)^(1/2)"),
            ParametricDomain::ProjectiveSimplex
        )),
        "regular factors require a nonprojective domain"
    );
}

/// Tanh-sinh quadrature of every one-dimensional sector kernel. It converges
/// exponentially despite the logarithms at x = 0, so f64 rounding dominates.
fn integrate(integral: &GeneratedIntegral) -> Vec<f64> {
    let mut kernels = integral.compile().unwrap();
    let mut result = kernels.exact_coefficients().to_vec();
    let h = 1.0 / 32.0;
    for kernel in kernels.sectors_mut() {
        assert_eq!(kernel.dimension(), 1);
        let mut values = vec![0.0; result.len()];
        for k in -128..=128 {
            let t = f64::from(k) * h;
            let s = std::f64::consts::FRAC_PI_2 * t.sinh();
            let x = 1.0 / (1.0 + (-2.0 * s).exp());
            let weight = h * std::f64::consts::FRAC_PI_2 * t.cosh() / (2.0 * s.cosh().powi(2));
            kernel.evaluate(&[x], &mut values).unwrap();
            for (sum, value) in result.iter_mut().zip(&values) {
                *sum += weight * value;
            }
        }
    }
    result
}

#[test]
fn regular_square_root_reproduces_exact_laurent_coefficients() {
    // int_0^1 x^(-1+eps) sqrt(1+x) dx = 2F1(-1/2, eps; 1+eps; -1)/eps. The
    // coefficients of eps^-1 .. eps^2 are 1, 2 sqrt(2) - 2 - 2 log((1+sqrt(2))/2)
    // and two more from the Taylor series of the hypergeometric function (mpmath at
    // 50 digits, equal to the subtracted integrals of log(x)^k/k!; rounded to f64).
    let input = integrand(
        vec![symbol!("x")],
        ParametricDomain::UnitCube,
        vec![parse!("-1+eps")],
        vec![sqrt_one_plus_x(FactorRole::Regular)],
    )
    .unwrap();
    let options = GenerationOptions {
        max_order: 2,
        ..Default::default()
    };
    let generated = generate(&input, &options, |_| ControlFlow::Continue(())).unwrap();
    assert_eq!(generated.orders(), &[-1, 0, 1, 2]);
    let exact = [
        1.0,
        0.451_974_311_826_994_66,
        -0.473_981_688_045_852_33,
        0.486_233_983_231_583_8,
    ];
    for (value, expected) in integrate(&generated).iter().zip(exact) {
        assert!(
            (value - expected).abs() < 1e-12,
            "{value} differs from {expected}"
        );
    }
}

#[test]
fn regular_factor_vanishing_on_a_mapped_coordinate_face_is_rejected() {
    let face = |parameters: Vec<Symbol>, singular: Vec<PolynomialFactor>, regular: &str| {
        let powers = vec![Atom::Zero; parameters.len()];
        let mut factors = singular;
        factors.push(PolynomialFactor::new(
            parse!(regular),
            parse!("-1+2*eps"),
            FactorRole::Regular,
        ));
        let input = integrand(parameters, ParametricDomain::UnitCube, powers, factors).unwrap();
        match generate(&input, &GenerationOptions::default(), |_| {
            ControlFlow::Continue(())
        }) {
            Err(GenerationError::Parametric(ParametricError::Invalid(message))) => message,
            Err(other) => panic!("unexpected error {other}"),
            Ok(_) => panic!("a regular factor with a zero on a mapped face was admitted"),
        }
    };
    // A zero on an original face of the cube.
    assert_eq!(
        face(vec![symbol!("x")], vec![], "(x+x^2)^(1/2)"),
        "a regular factor vanishes on a mapped coordinate face"
    );
    // A zero only at the corner x = y = 0, which the sector maps resolving
    // (x+y)^(-1/2+eps) blow up into a whole coordinate face.
    assert_eq!(
        face(
            vec![symbol!("x"), symbol!("y")],
            vec![PolynomialFactor::new(
                parse!("x+y"),
                parse!("-1/2+eps"),
                FactorRole::Singularity,
            )],
            "(x+y+x*y)^(1/2)",
        ),
        "a regular factor vanishes on a mapped coordinate face"
    );
}

#[test]
fn contour_generation_refuses_regular_factors() {
    let input = integrand(
        vec![symbol!("x")],
        ParametricDomain::UnitCube,
        vec![Atom::Zero],
        vec![
            PolynomialFactor::new(parse!("1+x"), parse!("-1-eps"), FactorRole::Singularity)
                .with_semantics(FactorSemantics::Causal),
            sqrt_one_plus_x(FactorRole::Regular),
        ],
    )
    .unwrap();
    let options = GenerationOptions {
        program_recipe: ProgramRecipe::FixedV1,
        ..Default::default()
    };
    match generate(&input, &options, |_| ControlFlow::Continue(())) {
        Err(GenerationError::Contour(message)) => assert_eq!(
            message,
            "regular factors are not supported by contour generation"
        ),
        Err(other) => panic!("unexpected error {other}"),
        Ok(_) => panic!("contour generation admitted a regular factor"),
    }
}

#[test]
fn numerical_dual_generation_refuses_regular_factors() {
    let input = integrand(
        vec![symbol!("x")],
        ParametricDomain::UnitCube,
        vec![parse!("-1+eps")],
        vec![sqrt_one_plus_x(FactorRole::Regular)],
    )
    .unwrap();
    let options = GenerationOptions {
        mode: GenerationMode::NumericalDual,
        ..Default::default()
    };
    match generate(&input, &options, |_| ControlFlow::Continue(())) {
        Err(GenerationError::Invariant(message)) => {
            assert_eq!(message, "regular factors require symbolic generation")
        }
        Err(other) => panic!("unexpected error {other}"),
        Ok(_) => panic!("numerical-dual generation admitted a regular factor"),
    }
}

#[cfg(feature = "threshold-decomposition")]
#[test]
fn threshold_generation_refuses_regular_factors() {
    use fastsecdec::threshold::generation::{Error, PreparationOptions, prepare};
    let input = integrand(
        vec![symbol!("x")],
        ParametricDomain::UnitCube,
        vec![Atom::Zero],
        vec![
            PolynomialFactor::new(parse!("1/2-x"), parse!("-1/2-eps"), FactorRole::Singularity)
                .with_semantics(FactorSemantics::Causal),
            sqrt_one_plus_x(FactorRole::Regular),
        ],
    )
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let error = prepare(
        std::sync::Arc::new(input),
        PreparationOptions::new(symbol!("t")),
        directory.path(),
        |_| ControlFlow::Continue(()),
    )
    .err()
    .unwrap();
    assert!(
        matches!(
            error,
            Error::Unsupported("regular factors are not supported by threshold generation")
        ),
        "unexpected error {error}"
    );
    assert!(
        std::fs::read_dir(directory.path())
            .unwrap()
            .next()
            .is_none()
    );
}
