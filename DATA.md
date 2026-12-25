# Where the questions come from

The questions, options and worked solutions come from
[jee_mains_pyqs_data_base](https://github.com/HostServer001/jee_mains_pyqs_data_base)
(MIT), release v007, which was itself collected from a subscription site. NTA
publishes its papers as images, so there is no official text to use.

`tools/import/build_bank.py` turns that file into `bank.db`. It keeps 14,943 of
the 14,973 questions, puts 144 papers from 2019 to 2025 back together by date
and shift, and maps every topic to an official NTA unit. Questions from before
2013 are from AIEEE, the exam JEE Main replaced.

- **Shown but not marked:** questions whose answer could not be checked, or whose
  figure is missing or damaged. They appear only in real papers.
- **Not in practice or custom papers:** topics NTA has removed from the syllabus.
- **Marking rules:** each year's come from NTA's own papers or bulletins, listed
  in `tools/import/rules.json`. A paper is published when its rules have such a
  source and at least 80% of its questions can be marked.
- **Difficulty** is the source's label, not NTA's. Few questions are marked Hard.

## Numerical answers (23 December 2026)

The source has no answer field for numerical questions, only a worked solution.

1. Two readers each read the final value from the worked solution of 2,865
   questions. Neither saw the other's answers, and they were told not to solve
   the question. They gave the same number for 2,671. The other 194 had at
   least one "cannot tell". The two never gave different numbers, which is
   suspiciously close, so treat them as little more than one reading. The
   evidence that counts is in steps 2 to 5.
2. Each agreed value was compared with NTA's final answer keys. The keys use
   NTA's own question ids, which the source lacks, so a value is checked
   against the official answers for its paper and subject.
3. The lead checked 150 of the 2,616 values left after step 2, chosen with
   `random.Random(2026)`. All 150 were right. The bar was 149.
4. No key for 2020 had been found then, so its 195 values were also solved from scratch
   by people who had not seen the solutions. 185 matched exactly. Three differed
   only in the last digit and were kept. Seven became unsure.
5. The reviewer solved 34 of the stored questions, picked at random, before
   seeing any answer. All 34 matched.

| Year | Agreed values | Matching the key | Rounded per NTA key | Made unsure |
|---|---|---|---|---|
| 2020 | 195 | see below | - | - |
| 2021 | 634 | 625 | 2 | 7 |
| 2022 | 561 | 550 | 2 | 9 |
| 2023 | 592 | 577 | 2 | 13 |
| 2024 | 467 | 449 | 12 | 6 |
| 2025 | 222 | 220 | 1 | 1 |
| Total | 2,671 | 2,421 | 19 | 36 |

The table shows step 2. One rounded value from 2025 was dropped later, because
NTA's 0 for a time of 0.01 s teaches nothing. Twelve more, five of them from 2020,
were dropped when questions were compared with NTA's keys one by one (next section).
`tools/import/numeric_disputed.json` gives every reason.

This leaves 2,615 marked numerical questions, 183 of them from 2020. The other
648 are shown but not marked: 398 were not read because the question figure is
missing or NTA dropped the question, and 250 are unsure.

"Rounded per NTA key" means the solution stops at a value such as 45.75 and the
key has 46. It is used only when exactly one official answer fits and no other
question claims it. The three values that failed that rule are unsure.

A whole-number answer needs an exact match, so 51 questions with a rounded answer
that did not say so now end with "(Round off to the nearest whole number.)": the 18
remaining ones rounded per NTA key, and 33 whose solution rounds at the end. They
are listed in `tools/import/round_off.json` with the value before rounding.

**Errors that may remain.** The key check is by paper and subject, so a wrong
value can fit by chance: about one in five overall, one in three for whole
numbers up to 20. We estimate 5 to 10 wrong values among the 2,421 that match.
This is a rough estimate. The hand check and the reviewer's 34 together only show
that the error rate is probably below 2%. For 2020, the 183 values left were each confirmed by a separate
solution, apart from last-digit differences in three of them.

**Sources.** The keys are listed in `tools/import/official_numericals.json`.
Both 2022 keys are titled "Provisional Final Key". They do not name subjects, so
the subject order of each shift was worked out from the readings.

## Answers compared with NTA's keys (December 2026)

NTA's question papers were matched to ours question by question, by their text.
That ties each question to NTA's own id, and so to its final answer. 77 answers
that did not fit the key are no longer marked: 65 to multiple choice questions and
12 to numerical ones. NTA had dropped 28 of these questions, and accepted more than one
answer to ten others.
`tools/import/disputed.json` and `numeric_disputed.json` give NTA's value for each.
A key can be wrong too, and the entry says so where we worked it out again. Many
options are formulas or pictures that could not be compared by their text. Another
1,373 of those questions were compared by eye, by readers who saw neither our answer
nor NTA's. Marked answers from papers we could not match to NTA's have not been checked.

**The 2020 keys are copies from other sites.** NTA's own copies were not found.

- January: [a PDF on zollege.in](https://static.zollege.in/public/image/3b652664c8eb997410ee37266aef50d1.pdf),
  headed "Final Answer Keys on which score compiled on 17.01.2020". NTA's paper
  for that month shows no question ids, so the two are lined up by question number.
  All 42 numerical answers that could be compared agree.
- September: [the text on aglasem.com](https://docs.aglasem.com/view/12e8fe9c-2d77-11eb-9807-02f21f5619c4).
  For all 570 questions whose option numbers could be read in NTA's paper, they are
  the numbers the key uses. The copy lists every question twice, and both lists agree.

## JEE Advanced

515 questions from JEE Advanced 2016 to 2023 come from
[JEEBench](https://github.com/dair-iitd/jeebench) (MIT), collected by researchers
at IIT Delhi (Arora, Singh and Mausam, EMNLP 2023). It has no question that needs a
figure and no worked solutions. `tools/import/advanced/` keeps it as published, and
`fixes.json` lists the misprints we corrected. The answers are JEEBench's: we have
not compared them with the official keys. Two independent readings sorted the
questions into chapters and agreed on 92% of them; the rest were settled by hand.

## NEET

1,080 questions from NEET 2017 to 2024 come from
[dipikakhullar/neet](https://huggingface.co/datasets/dipikakhullar/neet) (MIT), which
collected them from a coaching site and calls them "fair use". `tools/import/neet/` keeps
the English file as published; `keep.json` lists the questions used, with the chapter.

- **Answers:** a model solved every text question without seeing the given answer. Only
  questions where both agreed are used. For 2017 to 2024 they agreed on about 96%. The
  2021 answers were also compared with NTA's final key: 187 of 200 match by question number.
- **2016 is left out.** Its answers agreed only 28% of the time, so they are wrong in the source.
- **Pictures:** questions that need one are left out.
- **Syllabus:** 46 of the 1,080, from Chemistry chapters NTA has removed, are not offered.
- **Chapters** were sorted by the same model, once.
