//! A head fitted onto a frozen model several times over, and the mean of those fits.
//!
//! The second look has some fifty times more features than its budget, so that the order of its frames settles many rare words:
//! three fits of cycle v106 broke three, one and two rows of the field barrier, other rows each, and the mean of the three
//! none. On the words of ordinary text typed in the other layout the fits left 1276 to 2479 of 12 403 and their mean 1264.
use ks_cast::To as _;
use ks_text::py_round_ndigits;
use serde::Serialize;

use crate::kernel::{Packed, softmax};
use crate::physical::sha256;
use crate::{ACTIONS, DETERMINISTIC_ROUNDING_DECIMALS, LOG_LOSS_PROBABILITY_FLOOR};

/// Rows as the fits of a head read them: those that hold a feature of it.
struct HeadRows {
    /// What the frozen model gives each row, in the exponent.
    stands: Vec<[f64; ACTIONS]>,
    /// The head's features alone, by their number among them.
    rows: Packed,
}

impl HeadRows {
    /// `data`, changed in place: the frames of the second look take gigabytes. `numbers` holds at each place of the weights the
    /// number of the head's feature there.
    fn new(mut data: Packed, base: &[f64], numbers: &[Option<u32>]) -> HeadRows {
        let (mut stands, mut entries, mut start) = (Vec::new(), 0, 0);
        for row in 0..data.rows() {
            let end = data.offsets[row + 1].to::<usize>();
            let (first, mut stand) = (entries, [0.0; ACTIONS]);
            for entry in start..end {
                let (place, value) = (data.indices[entry].to::<usize>(), data.values[entry]);
                if let Some(number) = numbers[place] {
                    data.indices[entries] = number;
                    data.values[entries] = value;
                    entries += 1;
                } else {
                    for (slot, weight) in stand.iter_mut().zip(at(base, place)) {
                        *slot += weight * value;
                    }
                }
            }
            start = end;
            if entries == first {
                continue;
            }
            let kept = stands.len();
            data.labels[kept] = data.labels[row];
            data.importance[kept] = data.importance[row];
            data.offsets[kept + 1] = entries.to::<u64>();
            stands.push(stand);
        }
        data.labels.truncate(stands.len());
        data.importance.truncate(stands.len());
        data.offsets.truncate(stands.len() + 1);
        data.indices.truncate(entries);
        data.values.truncate(entries);
        data.indices.shrink_to_fit();
        data.values.shrink_to_fit();
        HeadRows { stands, rows: data }
    }

    /// The features of a row, each with its value.
    fn features(&self, row: usize) -> impl Iterator<Item = (usize, f64)> {
        let span = self.rows.offsets[row].to::<usize>()..self.rows.offsets[row + 1].to::<usize>();
        self.rows.indices[span.clone()].iter().map(|index| index.to::<usize>()).zip(self.rows.values[span].iter().copied())
    }

    /// The probabilities a row comes to with the head's weights added to what the frozen model gives it.
    fn answer(&self, row: usize, weights: &[f64]) -> [f64; ACTIONS] {
        let mut moved = [0.0; ACTIONS];
        for (number, value) in self.features(row) {
            for (slot, weight) in moved.iter_mut().zip(&weights[number * ACTIONS..(number + 1) * ACTIONS]) {
                *slot += weight * value;
            }
        }
        let mut answer = self.stands[row];
        for (slot, value) in answer.iter_mut().zip(moved) {
            *slot += value;
        }
        softmax(&mut answer);
        answer
    }

    /// The log loss of the rows, by their importance.
    fn loss(&self, weights: &[f64]) -> f64 {
        ks_lang::py_sum((0..self.stands.len()).map(|row| -self.rows.importance[row] * self.answer(row, weights)[usize::from(self.rows.labels[row])].max(LOG_LOSS_PROBABILITY_FLOOR).ln()))
    }
}

/// What a head is fitted on.
pub struct HeadFrames {
    train: HeadRows,
    checks: Vec<HeadRows>,
    features: Vec<(usize, f64)>,
}

impl HeadFrames {
    /// `train` are the frames of TRAIN, `checks` those of DEVELOPMENT, which choose the epoch of each fit: of both the ones that
    /// hold a feature of the head. `base` are the weights of the frozen model, zero at the head's `features`: where each of them
    /// stands among the weights, and its mass in TRAIN. Without frames to learn from or to choose the epochs on there is no head.
    pub fn new(train: Packed, checks: Vec<Packed>, base: &[f64], features: Vec<(usize, f64)>) -> Result<HeadFrames, String> {
        let mut numbers: Vec<Option<u32>> = vec![None; base.len() / ACTIONS];
        for (number, &(place, _)) in features.iter().enumerate() {
            numbers[place] = Some(number.to::<u32>());
        }
        let rows = |data: Packed| HeadRows::new(data, base, &numbers);
        let frames = HeadFrames { train: rows(train), checks: checks.into_iter().map(rows).collect(), features };
        let (fitted, checked) = frames.rows();
        if fitted == 0 || checked == 0 {
            return Err(format!("{fitted} frames of its own to fit the head on and {checked} of development to choose its epochs on"));
        }
        Ok(frames)
    }

    /// How many frames of TRAIN and of DEVELOPMENT hold a feature of the head.
    #[must_use]
    pub fn rows(&self) -> (usize, usize) {
        (self.train.stands.len(), self.checks.iter().map(|check| check.stands.len()).sum())
    }

    fn loss(&self, weights: &[f64]) -> f64 {
        let mass = ks_lang::py_sum(self.checks.iter().flat_map(|check| check.rows.importance.iter().copied()));
        ks_lang::py_sum(self.checks.iter().map(|check| check.loss(weights))) / mass
    }

    /// The `maximum` features of most worth, by number: the reach of a feature's weights times the root of its mass. By mass
    /// alone the budget goes to the features every frame holds, which tell nothing apart.
    fn of_most_worth(&self, weights: &[f64], maximum: usize) -> Vec<usize> {
        let mut worth: Vec<(f64, usize)> = self
            .features
            .iter()
            .enumerate()
            .map(|(number, &(_, mass))| {
                let row = at(weights, number);
                ((row.iter().copied().fold(f64::MIN, f64::max) - row.iter().copied().fold(f64::MAX, f64::min)) * mass.sqrt(), number)
            })
            .filter(|&(worth, _)| worth > 0.0)
            .collect();
        worth.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        worth.truncate(maximum);
        let mut numbers: Vec<usize> = worth.into_iter().map(|(_, number)| number).collect();
        numbers.sort_unstable();
        numbers
    }
}

/// How a head is fitted: `fits` times, each on a draw of `share` of its frames, for `ranking_epochs` with every feature to
/// choose the `maximum` of most worth and then for `epochs` with those.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repeats {
    pub fits: usize,
    pub share: f64,
    pub ranking_epochs: usize,
    pub epochs: usize,
    pub maximum: usize,
    pub rate: f64,
}

/// The mean of the fits.
#[derive(Clone, Debug, PartialEq)]
pub struct MeanHead {
    /// The weights of the features kept, by place, in the order of the features.
    pub weights: Vec<(usize, [f64; ACTIONS])>,
    /// The epoch each fit stopped at and its loss on DEVELOPMENT.
    pub epochs: Vec<(usize, f64)>,
    /// The loss of the mean on DEVELOPMENT.
    pub loss: f64,
}

/// What the development record of a fit says of a mean head.
#[derive(Debug, Serialize)]
pub struct MeanRecord {
    pub features: usize,
    pub loss: f64,
    pub fits: Vec<FitRecord>,
}

/// One fit of a mean head: the epoch it stopped at and its loss on DEVELOPMENT.
#[derive(Debug, Serialize)]
pub struct FitRecord {
    pub selected_epoch: usize,
    pub loss: f64,
}

impl MeanHead {
    #[must_use]
    pub fn record(&self) -> MeanRecord {
        let fits = self.epochs.iter().map(|&(selected_epoch, loss)| FitRecord { selected_epoch, loss }).collect();
        MeanRecord { features: self.weights.len(), loss: self.loss, fits }
    }
}

fn at(weights: &[f64], place: usize) -> [f64; ACTIONS] {
    let mut row = [0.0; ACTIONS];
    row.copy_from_slice(&weights[place * ACTIONS..(place + 1) * ACTIONS]);
    row
}

/// The rows of one fit, in the order it reads them: `share` of them, drawn and put in order by digest.
fn drawn(rows: usize, share: f64, fit: usize) -> Vec<usize> {
    let mut keyed: Vec<([u8; 32], usize)> = (0..rows).map(|row| (sha256(&format!("fit {fit} row {row}")), row)).collect();
    keyed.sort_unstable();
    keyed.truncate((rows.to::<f64>() * share).ceil().to::<usize>());
    keyed.into_iter().map(|(_, row)| row).collect()
}

/// One pass of a fit over `order`: each row's gradient moves the weights before the next row is read (`kernel::epoch`), those
/// whose accumulator is finite.
fn pass(frames: &HeadRows, order: &[usize], weights: &mut [f64], accumulators: &mut [f64], repeats: &Repeats) {
    for &row in order {
        let answer = frames.answer(row, weights);
        let (label, importance) = (usize::from(frames.rows.labels[row]), frames.rows.importance[row]);
        let mut gradient = [0.0; ACTIONS];
        for (action, slot) in gradient.iter_mut().enumerate() {
            let wanted = if action == label { 1.0 } else { 0.0 };
            *slot = importance * (answer[action] - wanted);
        }
        for (number, value) in frames.features(row) {
            let range = number * ACTIONS..(number + 1) * ACTIONS;
            for ((weight, accumulator), slope) in weights[range.clone()].iter_mut().zip(&mut accumulators[range]).zip(gradient) {
                let step = slope * value;
                *accumulator += step * step;
                *weight -= repeats.rate * step / accumulator.sqrt();
            }
        }
    }
}

/// One fit: the weights at the epoch its frames of DEVELOPMENT rank best, that epoch and its loss.
fn one_fit(frames: &HeadFrames, repeats: &Repeats, fit: usize) -> (Vec<f64>, usize, f64) {
    let order = drawn(frames.train.stands.len(), repeats.share, fit);
    let length = frames.features.len() * ACTIONS;
    let (mut weights, mut accumulators) = (vec![0.0; length], vec![1.0; length]);
    for _ in 0..repeats.ranking_epochs {
        pass(&frames.train, &order, &mut weights, &mut accumulators, repeats);
    }
    accumulators.fill(f64::INFINITY);
    for number in frames.of_most_worth(&weights, repeats.maximum) {
        accumulators[number * ACTIONS..(number + 1) * ACTIONS].fill(1.0);
    }
    weights.fill(0.0);
    let mut best = (weights.clone(), 0, f64::INFINITY);
    for epoch in 1..=repeats.epochs {
        pass(&frames.train, &order, &mut weights, &mut accumulators, repeats);
        let loss = frames.loss(&weights);
        if loss < best.2 {
            best = (weights.clone(), epoch, loss);
        }
    }
    best
}

/// The head fitted `repeats.fits` times and the mean of its weights, rounded, the `repeats.maximum` features of most worth in it
/// kept. `jobs` fits go on at once.
#[must_use]
pub fn mean_head(frames: &HeadFrames, repeats: &Repeats, jobs: usize) -> MeanHead {
    let mut mean = vec![0.0; frames.features.len() * ACTIONS];
    let mut epochs = Vec::new();
    let numbers: Vec<usize> = (0..repeats.fits).collect();
    for together in numbers.chunks(jobs.max(1)) {
        let fitted: Vec<(Vec<f64>, usize, f64)> = std::thread::scope(|scope| {
            let running: Vec<_> = together.iter().map(|&fit| scope.spawn(move || one_fit(frames, repeats, fit))).collect();
            running.into_iter().map(|thread| thread.join().expect("a fit of the head")).collect()
        });
        for (weights, epoch, loss) in fitted {
            for (sum, weight) in mean.iter_mut().zip(&weights) {
                *sum += weight;
            }
            epochs.push((epoch, loss));
        }
    }
    let fits = repeats.fits.to::<f64>();
    let rounded = |value: f64| py_round_ndigits(value / fits, DETERMINISTIC_ROUNDING_DECIMALS).expect("a finite weight");
    let mut kept = vec![0.0; mean.len()];
    let mut weights = Vec::new();
    for number in frames.of_most_worth(&mean, repeats.maximum) {
        let row = at(&mean, number).map(rounded);
        kept[number * ACTIONS..(number + 1) * ACTIONS].copy_from_slice(&row);
        weights.push((frames.features[number].0, row));
    }
    MeanHead { weights, epochs, loss: frames.loss(&kept) }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    const REPEATS: Repeats = Repeats { fits: 3, share: 0.7, ranking_epochs: 1, epochs: 4, maximum: 2, rate: 0.15 };

    /// Frames of a head with three features of its own around the one of the frozen model: the first tells `convert` from
    /// `keep` in nine frames of ten, the second stands in every frame but the first, the third in one.
    fn packed(count: usize) -> Packed {
        let names: Vec<String> = ["tells", "base", "always", "once"].map(str::to_owned).to_vec();
        let rows: Vec<(Vec<(String, f64)>, u8, f64)> = (0..count)
            .map(|row| {
                let converts = row % 2 == 1;
                let mut features = vec![("base".to_owned(), 1.0)];
                if row > 0 {
                    features.push(("always".to_owned(), 1.0));
                }
                if row > 0 && converts != (row % 10 == 0) {
                    features.push(("tells".to_owned(), 1.0));
                }
                if row == 3 {
                    features.push(("once".to_owned(), 1.0));
                }
                (features, u8::from(converts), 1.0)
            })
            .collect();
        Packed::build(rows.iter().map(|(features, label, importance)| (features.as_slice(), *label, *importance)), &names).expect("rows")
    }

    fn frames(lean: f64) -> HeadFrames {
        let mut base = vec![0.0; 4 * ACTIONS];
        base[ACTIONS + 1] = lean;
        HeadFrames::new(packed(200), vec![packed(40)], &base, vec![(0, 100.0), (2, 200.0), (3, 1.0)]).expect("frames")
    }

    #[test]
    fn the_mean_of_the_fits_keeps_the_features_of_most_worth_by_their_places() {
        let head = frames(0.25);
        let mean = mean_head(&head, &REPEATS, 2);
        assert_eq!((mean.weights.len(), mean.epochs.len()), (2, 3));
        assert_eq!(mean.weights[0].0, 0, "the feature that tells is of most worth");
        let tells = mean.weights[0].1;
        assert!(tells[1] > tells[0], "{tells:?}");
        assert!(mean.loss.is_finite() && mean.loss < head.loss(&[0.0; 3 * ACTIONS]), "{}", mean.loss);
        assert!(mean.epochs.iter().all(|&(epoch, loss)| (1..=4).contains(&epoch) && loss.is_finite()));
        // As many fits at once as there are, or one after another: the same mean, which is that of the fits one by one.
        assert_eq!(mean, mean_head(&head, &REPEATS, 8));
        let each: Vec<f64> = (0..3).map(|fit| at(&one_fit(&head, &REPEATS, fit).0, 0)[1]).collect();
        assert!((each.iter().sum::<f64>() / 3.0 - tells[1]).abs() < 1e-8, "{each:?}");
        // Without frames there is nothing to fit, and none to choose an epoch on.
        let (base, nothing) = (vec![0.0; 4 * ACTIONS], Packed { offsets: vec![0], ..Packed::default() });
        assert!(HeadFrames::new(packed(10), vec![nothing.clone()], &base, vec![(0, 1.0)]).is_err_and(|error| error.contains("and 0 of development")));
        assert!(HeadFrames::new(nothing, vec![packed(10)], &base, vec![(0, 1.0)]).is_err_and(|error| error.starts_with("0 frames")));
    }

    #[test]
    fn the_rows_hold_what_the_frozen_model_gives_and_the_features_of_the_head_alone() {
        let head = frames(0.25);
        // The first row holds no feature of the head.
        assert_eq!(head.rows(), (199, 39));
        let rows = &head.train;
        assert_eq!((rows.rows.offsets.len(), rows.rows.labels.len(), rows.rows.importance.len()), (200, 199, 199));
        assert!(rows.stands.iter().all(|stand| (stand[1] - 0.25).abs() < f64::EPSILON && stand[0].abs() < f64::EPSILON));
        let numbers = |row: usize| rows.features(row).map(|feature| feature.0).collect::<Vec<_>>();
        assert_eq!((numbers(0), numbers(1), numbers(2)), (vec![1, 0], vec![1], vec![1, 0, 2]));
        assert_eq!(&rows.rows.labels[..4], &[1, 0, 1, 0]);
    }

    #[test]
    fn each_fit_draws_its_share_of_the_frames_in_an_order_of_its_own() {
        let (first, second) = (drawn(100, 0.6, 0), drawn(100, 0.6, 1));
        assert_eq!((first.len(), second.len()), (60, 60));
        assert_ne!(first, second);
        assert_eq!(first, drawn(100, 0.6, 0));
        let mut whole = drawn(100, 1.0, 2);
        assert_ne!(whole, (0..100).collect::<Vec<usize>>());
        whole.sort_unstable();
        assert_eq!(whole, (0..100).collect::<Vec<usize>>());
        // A feature with no weight is of no worth.
        assert!(frames(0.0).of_most_worth(&[0.0; 3 * ACTIONS], 2).is_empty());
    }
}
