// Copyright (C) 2026 the Kelvaroq contributors.
// SPDX-License-Identifier: GPL-3.0-or-later

// Build 24: where a pixel's three words of its ray's hit begin. The console's programs work it out in f32,
// uint(3.0 * (width * y + x)), which holds every whole number only up to 2^24: traced at every pixel of
// 3840 x 2160, the pixels from line 1456 on would share words with their neighbours. With
// KELVAROQ_HIT_WORDS_EXACT (the engine's own forms, crates/kelvaroq-gpu/src/pipeline/shader_replace/hit_words.rs)
// the place is exact there, as the translator makes it in the title's programs that read the words
// (crates/kelvaroq-shader/src/emit/hit_words.rs: the same limit, the same sum). Without it nothing changes.
#ifndef HIT_WORDS_HLSLI
#define HIT_WORDS_HLSLI
#define KELVAROQ_HIT_WORDS_EXACT 1
#ifdef KELVAROQ_HIT_WORDS_EXACT
// `pixel`: the pixel's number; `rounded`: its first word's place as the console works it out.
uint hit_words_at(float pixel, uint rounded)
{
    return pixel >= 5592405.5f ? 3u * uint(pixel) : rounded;
}
#else
#define hit_words_at(pixel, rounded) (rounded)
#endif
#endif
