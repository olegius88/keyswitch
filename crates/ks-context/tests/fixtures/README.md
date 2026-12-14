Answers of the last Python build (0.66.2) on made-up files and on public words: the dictionaries the program ships with and a few
phrases. The tests compare the Rust code with them on every run; no real typing goes in here.

The rows of a token of two to five letters in capitals alone or after Russian text are answered by the Rust code that added
the upper-case head (10.11.2026), not by the Python: the head's features, and the lone-word, short-message and known-reply
heads, which no longer answer such a token, changed them on purpose (132 rows of the five `predict` and `decide` files,
written by these tests run once with every differing row written back). Since the head answers only a pair its counts
settle (15.11.2026), the 42 of those rows whose pair the counts leave alive (`НЕ`, `ЧТО`, `BP` for `ИЗ`) hold the Python's
answer again, written back the same way. The features of a token of two or three Russian letters whose Latin reading is a
common word, with a letter before it and a space or a sign after it, are the Rust code's that added the common-reading head
(14.11.2026): 7 rows of `predict_synthetic`, written back the same way; their predictions are the installed pair's as
before. The `letter|` features of a one-letter token right after a Latin word or same-line numeric/version tokens are
the Rust code's that replaced the shared lexical copy with compact, role-free, per-letter-unbiased evidence factored by
`(after_origin, case, trusted_ru, clause_cyr)` (06.12.2026): 91 rows across `predict` (23), `predict_synthetic` (50) and
`predict_decisions` (18), with zero non-`letter|` feature or question changes, written back the same way. The `alnum|`
features and the letters-and-digits question of a token of letters and digits are the Rust code's that added patterns,
letter families, units after digits, earlier readings, names of one capital letter read apart and the counts of general
text to the head (12.12.2026): 32 rows of `predict_synthetic`, with zero other feature, question or prediction changes,
written back the same way. The `numbered|` features and question of a token of two letters or more and digits are the Rust
code's that gave such tokens a head of their own (13.12.2026): 30 rows of `predict_synthetic`, whose `alnum|` features went,
and 58 that name the new question, with zero other changes, written back the same way. The features of a token in
capitals typed in Russian letters, which a head of its own answers without the shared features beside it, are the Rust
code's that made it so (14.12.2026): 47 rows of `predict` (5), `predict_synthetic` (36) and `predict_decisions` (6), whose
features are all `upperru|` now, with zero question changes, written back the same way. Every other row is still the
Python's answer. A prediction is compared only while the installed pair is the one that answered it.
