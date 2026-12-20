package com.intrepion.ochrereach

/** UI selection only; it isn't serialized with the island. */
internal enum class BuildingMaterial(val edit: IslandSession.Edit) {
    OCHRE(IslandSession.Edit.OCHRE),
    CLAY(IslandSession.Edit.CLAY),
    CHALK(IslandSession.Edit.CHALK),
    TIMBER(IslandSession.Edit.TIMBER),
    TEAL(IslandSession.Edit.TEAL);

    fun next(): BuildingMaterial = entries[(ordinal + 1) % entries.size]
}
