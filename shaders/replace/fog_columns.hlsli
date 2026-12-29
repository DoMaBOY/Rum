// Copyright (C) 2026 the Kelvaroq contributors.
// SPDX-License-Identifier: GPL-3.0-or-later

// Build 28: which columns of a froxel volume a group of 8 x 8 threads writes its averages into.
// The console's programs write one column a group, the one its chosen lane's pixel is in: right while the volume
// has a column for each group, as on the console. The volumetrics' highest quality at 3840 x 2160 makes 320 x 180
// columns for 240 x 135 groups: one column and one row in four are never written, and show as a grid of dark
// dots in the water seen from under it. With KELVAROQ_FOG_COLUMNS (the engine's own forms,
// crates/kelvaroq-gpu/src/pipeline/shader_replace/fog_columns.rs) a group writes every column that is its own:
// from its first to the first of the group after it, so that each column has one group and none is left out. With as
// many columns as groups that is the console's own column. Without it nothing changes.
// The idea and the sum are the Coroq contributors' (GPL-3.0-or-later, COROQ_SUBMERGED_VOLUME_COLUMNS), which
// make them in the translation of the first of the three programs.
#ifndef FOG_COLUMNS_HLSLI
#define FOG_COLUMNS_HLSLI
#ifdef KELVAROQ_FOG_COLUMNS
// The first column (or row) of group `g`; `part`: one pixel's part of the picture; `columns`: the volume's.
// The same sum for a group's end and for the start of the one after it, bit for bit.
uint fog_first(uint g, float part, float columns)
{
    precise float group = part * 8.0f;
    precise float at = saturate(float(g) * group);
    precise float column = at * columns;
    column = column + 0.5f;
    return uint(floor(column));
}

static uint4 fog_own;                                             // x and y from, x and y to (not taken)

void fog_columns_of(uint3 gid, float2 part, float2 columns)
{
    fog_own = uint4(fog_first(gid.x, part.x, columns.x), fog_first(gid.y, part.y, columns.y),
                    fog_first(gid.x + 1u, part.x, columns.x), fog_first(gid.y + 1u, part.y, columns.y));
}
#define FOG_COLUMNS_OF(gid, part, columns) fog_columns_of(gid, part, columns)
#define FOG_EACH_COLUMN(fx, fy) \
    for (uint fog_y = fog_own.y; fog_y < fog_own.w; fog_y++) \
        for (uint fog_x = fog_own.x; fog_x < fog_own.z; fog_x++)
#define FOG_COLUMN(fx, fy) fog_x, fog_y
#else
#define FOG_COLUMNS_OF(gid, part, columns)
#define FOG_EACH_COLUMN(fx, fy)
#define FOG_COLUMN(fx, fy) fx, fy
#endif
#endif
