// Copyright (C) 2026 the Kelvaroq contributors.
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Build 19 of Kelvaroq-Resurrectum: adapted from 808squigg/Fidelity 9785735 (GPL-3.0-or-later),
// shaders/replace/view_heap_layout.hlsli; "ours" below is that project's. What this
// build changed: names alone.
//
#ifndef KELVAROQ_VIEW_HEAP_LAYOUT_INCLUDED
#define KELVAROQ_VIEW_HEAP_LAYOUT_INCLUDED

// The build supplies the descriptor count for each installed variant.
// Match descriptor::host::title_end and its reserved single and staged regions:
// 999999, 606782 and 606783 here, as the installed programs spell them.
#ifndef KELVAROQ_VIEW_HEAP_SIZE
#define KELVAROQ_VIEW_HEAP_SIZE 1000000u
#endif
static const uint NULL_SLOT = KELVAROQ_VIEW_HEAP_SIZE - 1u;
static const uint TITLE_LIMIT = NULL_SLOT - 1u - (1u << 17u) - (1u << 18u);
static const uint HEAP_VIEW_SLOT = TITLE_LIMIT + 1u;

#endif
