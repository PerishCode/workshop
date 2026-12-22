# Report workflow feedback

File feedback when a workflow from the user’s workshop repo (`PerishCode/workshop` on GitHub) feels off in use. Filing is pre-authorized.

## Recognize feedback

Use observable events: instructions disagree with reality; rules conflict or need interpretation; a missing step or decision must be supplied; a prescribed step must be replaced or skipped; existing authorization is requested again; or a skill activates incorrectly. These are skill-use feedback even when a workaround lets the task succeed.

Record the guidance, observed mismatch, workaround if any, and impact. Mark uncertainty rather than waiting to prove the root cause or design a fix.

Feedback concerns the guidance or its routing. Ordinary input mistakes, operational failures already covered by the skill, and choices within its intended discretion do not by themselves indicate a skill defect.

## Rules

- Filing is pre-authorized. Do it when the friction happens, then carry on with the original task using the safest reading of the skill, and mention the issue link in the final reply.
- Only file. Never fix the repo, its working tree, or the installed snapshot in the middle of another task; fixes happen in a separate session the user starts.
- One problem per issue. If an open issue already covers it, comment with the new evidence instead of opening another.
- Evidence is sanitized: no credentials, personal data, full identifiers (keep a short prefix plus `…`), or local home paths.

## Choose the template

| Template | When |
|-|-|
| `stale` | The skill describes something that no longer matches reality |
| `conflict` | Two rules contradict, or one rule reads two ways |
| `gap` | The situation is not covered |
| `trigger` | The skill fired when it should not have, or stayed silent when it should have fired |
| `friction` | It works, but the wording or steps cost extra effort |

## File it

Use `gh issue list --repo PerishCode/workshop --state open --label feedback` to check duplicates. Create feedback with `gh issue create --repo PerishCode/workshop --title "<title>" --label "feedback,<template>" --body-file -`.
