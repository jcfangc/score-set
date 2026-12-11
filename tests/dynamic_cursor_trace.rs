use core::cell::Cell;
use score_set::Evaluator;

#[test]
fn dynamic_cursor_operations_match_a_deterministic_reference_machine() {
    type TraceStage = dyn Fn(&Cell<usize>) -> (usize, usize) + Send + Sync;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for stage_count in [0, 1, 2, 64, 65, 3 + (rng.next() as usize % 29)] {
        let increments = (0..stage_count)
            .map(|_| (rng.next() % 7) as usize)
            .collect::<Vec<_>>();
        let stages: Vec<Box<TraceStage>> = increments
            .iter()
            .copied()
            .enumerate()
            .map(|(index, increment)| {
                Box::new(move |context: &Cell<usize>| {
                    context.set(context.get() + increment);
                    (index, context.get())
                }) as Box<TraceStage>
            })
            .collect();
        let evaluator = Evaluator::from_dynamic(stages);

        for _ in 0..8 {
            let mut expected_context = (rng.next() % 100) as usize;
            let mut expected_stage = 0;
            let mut cursor = evaluator.cursor(Cell::new(expected_context));
            for _ in 0..40 {
                let remaining = stage_count - expected_stage;
                match rng.next() % 4 {
                    0 => {
                        let expected = if expected_stage < stage_count {
                            expected_context += increments[expected_stage];
                            let item = (expected_stage, expected_context);
                            expected_stage += 1;
                            Some(item)
                        } else {
                            None
                        };
                        assert_eq!(cursor.next(), expected);
                    }
                    1 => {
                        let skip = rng.next() as usize % remaining.saturating_add(3);
                        let expected = if skip < remaining {
                            for increment in increments
                                .iter()
                                .copied()
                                .skip(expected_stage)
                                .take(skip + 1)
                            {
                                expected_context += increment;
                            }
                            let index = expected_stage + skip;
                            expected_stage = index + 1;
                            Some((index, expected_context))
                        } else {
                            for increment in &increments[expected_stage..] {
                                expected_context += increment;
                            }
                            expected_stage = stage_count;
                            None
                        };
                        assert_eq!(cursor.nth(skip), expected);
                    }
                    2 => {
                        expected_context = (rng.next() % 100) as usize;
                        cursor.context().set(expected_context);
                    }
                    _ => {
                        assert_eq!(cursor.into_context().get(), expected_context);
                        expected_context = (rng.next() % 100) as usize;
                        expected_stage = 0;
                        cursor = evaluator.cursor(Cell::new(expected_context));
                    }
                }
                assert_eq!(cursor.stage_num(), expected_stage);
                assert_eq!(cursor.len(), stage_count - expected_stage);
                assert_eq!(
                    cursor.size_hint(),
                    (
                        stage_count - expected_stage,
                        Some(stage_count - expected_stage)
                    )
                );
                assert_eq!(cursor.context().get(), expected_context);
                if expected_stage == stage_count {
                    assert_eq!(cursor.next(), None);
                    assert_eq!(cursor.next(), None);
                    assert_eq!(cursor.stage_num(), stage_count);
                    break;
                }
            }
        }
    }
}
