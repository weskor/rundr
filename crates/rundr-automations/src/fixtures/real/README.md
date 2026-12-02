# Captures from real agents

A capture here is a screen a real Claude Code, Codex, OpenCode or omp showed, written by `rundr automation why TERMINAL --capture FILE`, plus what a person who looked at it says it is (the `expect:` line). `every_real_capture_reads_as_its_expect_line_says` (`why_tests.rs`) reads every `*.txt` file in this folder and fails when rundr's pattern table and input-line shapes read the screen another way.

How to add one: `docs/automations.md`, "Checking rundr against a real agent". A capture holds what was on your screen: read it, and remove or change anything private, before you commit it.
