#include "ochre_mobile.h"
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    OchreGame *game = ochre_game_create(87);
    OchreCamera first = ochre_game_camera(game);
    if (first.y <= 0 || ochre_game_mesh(game).len == 0) return 1;
    for (int32_t i = 0; i < 600; ++i) {
        ochre_game_tick(game, i % 3 - 1, i % 5 - 2, i % 23 == 0);
        if (i % 9 == 0) ochre_game_look(game, i % 40 - 20, 1);
        if (i % 13 == 0) ochre_game_edit(game, OCHRE_BREAK);
    }
    size_t len = ochre_game_save_size();
    uint8_t *data = malloc(len);
    if (!data) return 1;
    bool saved = ochre_game_save(game, data, len);
    ochre_game_destroy(game);
    if (!saved) {
        free(data);
        return 1;
    }
    game = ochre_game_load(data, len);
    size_t written = game ? fwrite(data, 1, len, stdout) : 0;
    ochre_game_destroy(game);
    free(data);
    return written == len ? 0 : 1;
}
