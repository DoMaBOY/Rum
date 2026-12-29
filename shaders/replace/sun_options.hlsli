// Copyright (C) 2026 the Kelvaroq contributors.
// SPDX-License-Identifier: GPL-3.0-or-later
//
// sun_options.hlsli: the player's switches of the sun's shadow programs of this folder (build 19), user-data
// dword 2, which none of the programs reads otherwise. The engine writes it at each dispatch of theirs
// (crates/kelvaroq-gpu/src/presentation/upscale/rr/sun.rs). 0, everything on: four rays a pixel, the leaves
// by their alpha.

#ifndef KELVAROQ_SUN_OPTIONS_INCLUDED
#define KELVAROQ_SUN_OPTIONS_INCLUDED

// Set as main starts.
static uint sun_options = 0u;

// presentation::upscale::rr::sun::{ONE_RAY, TWO_RAYS, WHOLE_LEAVES}.
static const uint SUN_ONE_RAY = 1u;
static const uint SUN_TWO_RAYS = 2u;
static const uint SUN_WHOLE_LEAVES = 4u;

bool sun_whole_leaves()
{
    return 0u != (SUN_WHOLE_LEAVES & sun_options);
}

// Whether a pixel traces its four rays.
bool sun_four_rays()
{
    return 0u == ((SUN_ONE_RAY | SUN_TWO_RAYS) & sun_options);
}

// The extra rays a pixel traces, from the first to before the end: all three; the second alone with two rays
// (under Ray Reconstruction the pixel's own point of the disc turned half round, the best place for one more);
// none with one.
uint sun_ss_first()
{
    return sun_four_rays() ? 0u : 1u;
}

uint sun_ss_end()
{
    return sun_four_rays() ? 3u : ((0u != (SUN_ONE_RAY & sun_options)) ? 1u : 2u);
}

#endif
