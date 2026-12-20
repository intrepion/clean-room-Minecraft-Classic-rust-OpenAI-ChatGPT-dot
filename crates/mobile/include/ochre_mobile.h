#ifndef OCHRE_MOBILE_H
#define OCHRE_MOBILE_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* A handle is uniquely owned. Serialize calls on it and destroy it once.
 * Null handles are accepted; a non-null handle must be live and from this API.
 * Non-null caller buffers must be valid for their stated length and must not
 * reference memory owned by a game handle. No API retains a caller buffer. */
typedef struct OchreGame OchreGame;

typedef struct {
    float x, y, z;
    float direction_x, direction_y, direction_z;
} OchreCamera;

typedef struct {
    /* Borrowed until the next call on this handle. Copy or consume before
     * making another call; don't hand the pointer to an asynchronous GPU. */
    const float *data;
    /* Count of floats, not vertices or bytes. Vertices are XYZ then RGB. */
    size_t len;
} OchreMesh;

typedef enum {
    OCHRE_BREAK = 0,
    OCHRE_PLACE_OCHRE = 1,
    OCHRE_PLACE_CLAY = 2,
    OCHRE_PLACE_CHALK = 3,
    OCHRE_PLACE_TIMBER = 4,
    OCHRE_PLACE_TEAL = 5
} OchreEdit;

OchreGame *ochre_game_create(uint32_t seed);
/* Returns null for a malformed snapshot or wrong length. */
OchreGame *ochre_game_load(const uint8_t *bytes, size_t len);
void ochre_game_destroy(OchreGame *game);
void ochre_game_tick(OchreGame *game, int32_t lateral, int32_t forward, bool jump);
void ochre_game_look(OchreGame *game, int32_t dx, int32_t dy);
/* Returns false for no change, including unknown edit values. */
bool ochre_game_edit(OchreGame *game, uint8_t edit);
/* Read-only query: false for a null handle or no breakable block in reach. */
bool ochre_game_has_break_target(const OchreGame *game);
OchreCamera ochre_game_camera(OchreGame *game);
OchreMesh ochre_game_mesh(OchreGame *game);
size_t ochre_game_save_size(void);
/* Writes a snapshot only when the buffer is at least save_size() bytes. */
bool ochre_game_save(OchreGame *game, uint8_t *out, size_t capacity);

#ifdef __cplusplus
}
#endif
#endif
