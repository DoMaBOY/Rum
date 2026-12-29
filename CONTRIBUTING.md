# Contributing to Rum

The most useful contribution is a problem you can reproduce and a change someone else can verify. A good report, independent test, or confirmation that a bug is fixed on the latest release can save as much review time as a patch.

## Before you write code

Search open issues and PRs on [DoMaBOY/Rum](https://github.com/DoMaBOY/Rum). If someone has a fix, test it and share the result on that thread. Report bugs with the version, setup, and minimum reproduction. Remove personal paths and identifying data from evidence. Never upload saves, proprietary game content, caches, or unredacted dumps.

Small, obvious bug fixes can go straight to a PR. For larger changes, link the report or discussion. For new features, substantial design changes, and platform support, agree on scope with a maintainer first and link that decision. A measured regression counts as a bug.

## One problem per PR

Include every part needed for that fix, including configuration, translations, and recovery paths. Split unrelated cleanup. Credit upstream contributors (VODKA and community contributors) and link the original source when adapting other work. Maintain attribution and GPL-3.0-or-later license notices even if the original PR is replaced.

Use the [template](.github/pull_request_template.md) for drafts too. Give the steps that failed before, expected behavior, what you observed afterward, and what remains untested. A passing test count alone leaves the reviewer guessing.

- For UI and theme changes (launcher or F10 overlay), attach before and after screenshots, or a short recording for motion and timing. Keep these out of the repository.
- For graphics and performance, give the GPU, driver, scene, settings, [measurement method](docs/development/performance.md), and [cache state and invalidation](docs/development/shader-cache.md). Distinguish a shader validation result from a visible fix.
- For crashes, input, and saves, give a reproduction and the negative case that must continue to work. Use synthetic save data.
- For release, shader-pack, or core/launcher pairing changes, verify with `.\scripts\build-rum-pair.ps1` and `.\scripts\package-rum-release.ps1` so `rum.exe`, `rum-launcher.exe`, `RUM_BUILD_ID`, and `shader-replace/` stay aligned.
- Run [targeted checks](docs/development/testing.md). Say which checks or hardware were unavailable.

## AI disclosure

We accept work from any model. You own the result. End every PR with a visible `## AI Disclosure` section. If you used AI, identify the implementation model and harness, including delegates that wrote code. Separate review assistance. Use the name the tool actually reports. Never infer authorship from style.

```markdown
## AI Disclosure

No AI assistance used.