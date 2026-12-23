//! Les exercices de Kuulino, un module chacun. Un exercice prépare une question, décrit
//! les sons à jouer et évalue la réponse ; il ne joue rien et n'affiche rien lui-même.

pub mod accord_juste;
mod alea;
pub mod haut_ou_bas;
pub mod intervalles;

fn mediane(valeurs: &[f64]) -> Option<f64> {
    let mut triees = valeurs.to_vec();
    triees.sort_by(f64::total_cmp);
    let n = triees.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(triees[n / 2]),
        _ => Some((triees[n / 2 - 1] + triees[n / 2]) / 2.0),
    }
}
