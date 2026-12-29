// Copyright (C) 2026 the Kelvaroq contributors.
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Kelvaroq-Resurrectum, build 21. lamps.hlsli: what the ray-traced shadows of the lamps (the title's local
// lights) add to the text of CS_TraceShadowRays_Full (shaders/replace/07c93bfb77fecebb.compute.hlsl) to trace
// every pixel in the five CS_TraceShadowRays programs, and to leave the shadow raw while DLSS Ray
// Reconstruction takes the frames. The idea is the one 808squigg/Fidelity applies to the sun's shadow
// (sun_rr.hlsli beside this folder); neither that project nor dilih's has it for the lamps, and no code of
// theirs is here.
//
// What the title does (read in the five programs): it sorts the lamps' 8 x 8 tiles into lists by the rays it
// has to spend, and one program runs for each list:
// - _Full (07c93bfb77fecebb): a ray for each pixel, a group for each tile;
// - _FullAdaptive (dbdbf36298727135) and _Half (002e93a6cc2aa355): a ray for each 2 x 1 pixels, a group for
//   each tile, the first with a second trace where the first ones disagree;
// - _Quarter (0e64f14fae060d04): a ray for each 2 x 2 pixels, a group for two tiles side by side;
// - _Eighth (96ccb14ef981fd85): a ray for each 4 x 2 pixels, a group for 2 x 2 tiles.
// The ray's result stands for all the pixels of its cell. In a tile that keeps no history (its shadow's caster
// moves, bit 1 of the tile's flags, or the lamp is new) nothing is averaged over the frames, and:
// - with a moving caster every frame takes frame 0's noise: the shadow is the same pattern of cells, frame after
//   frame, for the title's own denoiser to blur;
// - all five compare the depth the ray started from with the pixel's own, which they make negative where the
//   stencil says 1 or 2 in its low bits (by all signs the characters and the vehicles) or has bit 6: the two
//   then never agree, and each pixel there takes the mean of its wave quad's four rays. So on a character the
//   cells are 2 x 2 pixels in _Full (in _FullAdaptive for half of the pixels), 4 x 2 in _Half, 4 x 4 in _Quarter
//   and 8 x 2 in _Eighth, each measured on the programs themselves.
//
// Why it shows under Ray Reconstruction (the bench of build 21, preset F, 2/3 of the output's size): cells
// larger than a pixel are details of the picture to it, whether their noise is frozen or not. It kept them as
// they were (error over the penumbra 0.92 and 0.91 with one ray for 4 x 2 pixels, 0.47 with the mean of four
// rays), and it settled a ray for each pixel with its own noise each frame (0.18; 0.13 with two rays, 0.115
// with four; 0.106 for a shadow without noise). The mean of 2 x 2 pixels' rays, their noise changing, came out
// as close (0.110) but left a sharp edge in steps of 2 pixels.
//
// So here:
// - every group runs _Full's text over its one, two or four tiles, two waves of 32 for each (lampTile);
// - while Ray Reconstruction takes the frames (the word, user-data dword 0) a tile keeps this frame's rays
//   alone and is not listed for the denoiser; a pixel keeps its own rays' mean, on a character too, but where
//   they started from another surface than its own (more than 2.5 % nearer or farther, the title's measure for a
//   pixel's neighbours) and some of its 2 x 2 did not: those stand for it, as in the title; each ray's noise is a
//   hash of the pixel, the lamp and the frame (the seed, dword 1); a wave whose first rays disagree traces more
//   (dword 2), so the rays go where the penumbra is; a tile gets its block of the atlas where one ray for each
//   pixel would have given it one, and stands for its mean without a block, not for its first pixel; and a
//   pixel's byte of the atlas is its visibility in 8 bits (the lighting reads the whole byte), where the title has
//   6 and the count of the frames averaged;
// - the first frame after those reads no history (the word's other value): the atlas holds the raw bytes;
// - without Ray Reconstruction the noise, the average, the mean of the 2 x 2 and the denoiser are the title's, as
//   _Full has them.
//
// The words: user-data dwords 0 to 2, which none of the five reads (theirs are 4, 5 and 7).

#ifndef KELVAROQ_LAMPS_INCLUDED
#define KELVAROQ_LAMPS_INCLUDED

#define LAMP_THREADS (64 * KELVAROQ_LAMP_TILES)
// Where the program's own list of tiles is in its second table, and the denoiser's it adds to: the two change
// places from one program to the next.
#ifdef KELVAROQ_LAMP_LISTS_SWAPPED
#define LAMP_LIST 448u
#define LAMP_TO_DENOISE 416u
#else
#define LAMP_LIST 416u
#define LAMP_TO_DENOISE 448u
#endif
// The group's word that holds the tile's value.
#define LAMP_VALUE (1024u + lampTile)

// Which of the group's tiles the wave is a half of: 0; 1 the next in x; 2 and 3 those under them.
static uint lampTile;

// presentation::upscale::rr::lamps::ON and FRESH.
static const uint LAMPS_RAW = 0x52524c70u;
static const uint LAMPS_FRESH = 0x52524c71u;

bool lamp_raw(uint word)
{
    return LAMPS_RAW == word;
}

// The title's own shadow, but the last frame's atlas holds raw bytes: nothing of it is read.
bool lamp_fresh(uint word)
{
    return LAMPS_FRESH == word;
}

// The pixels of the tile at `corner` that are on a screen of `size`: the others trace nothing and hold 0.
float lamp_pixels(uint2 corner, float2 size)
{
    float2 inside = clamp(size - float2(corner), 0.0f, 8.0f);
    return max(inside.x * inside.y, 1.0f);
}

// The rays a pixel traces where its wave's first ones disagree. `options`: presentation::upscale::rr::lamps.
uint lamp_rays(uint options)
{
    return ((options & 1u) != 0u) ? 1u : (((options & 2u) != 0u) ? 2u : 4u);
}

uint lamp_hash(uint v)
{
    uint state = v * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

// The three bytes of noise a ray is made of, where the title reads them from its table: bytes 0 and 1 the point
// of the lamp the ray aims at, as a point of a square the title lays over the lamp's rectangle or its disc, byte 2
// how far from the surface the ray starts, some millimetres at most. The rays of a pixel are the points of a
// lattice moved by the pixel's own hash, so they share the lamp out.
uint lamp_noise(uint2 pixel, uint lamp, uint seed, uint ray, uint rays)
{
    uint h = lamp_hash(pixel.x + lamp_hash(pixel.y + lamp_hash(lamp + lamp_hash(seed))));
    uint3 bytes = (uint3(h, h >> 8u, h >> 16u) + ray * uint3(256u / rays, 158u, 97u)) & 255u;
    return bytes.x | (bytes.y << 8u) | (bytes.z << 16u);
}

// shadow_tile.hlsli for a group of several tiles: each tile's reductions have their own slots.
struct TileMoments
{
    uint2 lo;
    uint2 hi;
    float sum;
    float squares;
};

groupshared TileMoments tileParts[16 * KELVAROQ_LAMP_TILES];
groupshared uint tileVotes[16 * KELVAROQ_LAMP_TILES];
groupshared float tileDepths[16 * KELVAROQ_LAMP_TILES];

uint tilePartCount()
{
    return (64u + WaveGetLaneCount() - 1u) / WaveGetLaneCount();
}

// The slot of a part of the wave's tile.
uint tilePart(uint part)
{
    return lampTile * tilePartCount() + part;
}

bool tileAny(uint lane, bool predicate)
{
    uint voted = WaveActiveBitOr(uint(predicate));
    if (WaveIsFirstLane())
        tileVotes[tilePart(lane / WaveGetLaneCount())] = voted;
    GroupMemoryBarrierWithGroupSync();
    uint mask = tileVotes[tilePart(0u)];
    for (uint i = 1u; i < tilePartCount(); ++i)
        mask |= tileVotes[tilePart(i)];
    return mask != 0u;
}

float tileMin(uint lane, float depth)
{
    float nearest = WaveActiveMin(depth);
    if (WaveIsFirstLane())
        tileDepths[tilePart(lane / WaveGetLaneCount())] = nearest;
    GroupMemoryBarrierWithGroupSync();
    float result = tileDepths[tilePart(0u)];
    for (uint i = 1u; i < tilePartCount(); ++i)
        result = min(result, tileDepths[tilePart(i)]);
    return result;
}

TileMoments tileMoments(uint lane, uint2 codes, float visibility, float square)
{
    TileMoments part;
    part.lo = WaveActiveMin(codes);
    part.hi = WaveActiveMax(codes);
    part.sum = WaveActiveSum(visibility);
    part.squares = WaveActiveSum(square);
    if (WaveIsFirstLane())
        tileParts[tilePart(lane / WaveGetLaneCount())] = part;
    GroupMemoryBarrierWithGroupSync();
    TileMoments result = tileParts[tilePart(0u)];
    for (uint i = 1u; i < tilePartCount(); ++i)
    {
        TileMoments other = tileParts[tilePart(i)];
        result.lo = min(result.lo, other.lo);
        result.hi = max(result.hi, other.hi);
        result.sum += other.sum;
        result.squares += other.squares;
    }
    return result;
}

#endif
