#pragma once

#define assert(cond) ((cond) ? (void)0 : __builtin_trap())
