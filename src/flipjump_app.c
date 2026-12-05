#include <furi.h>
#include <gui/gui.h>
#include <gui/view_dispatcher.h>
#include "flipjump.h"

int32_t flipjump_app(void* p) {
    UNUSED(p);
    flipjump_start();  // основной игровой цикл
    return 0;
}
