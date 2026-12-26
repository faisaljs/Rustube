package com.ytdl.app

import java.text.Normalizer

internal object MediaNames {
    // Android reserves part of the 255-byte filename for pending items, duplicates and extensions.
    fun stem(title: String): String {
        val cleaned = Normalizer.normalize(title, Normalizer.Form.NFKC)
            .replace(Regex("""[^\p{L}\p{M}\p{N} ._-]"""), "_")
            .trim(' ', '.')
        val result = StringBuilder()
        var budget = 168
        var index = 0
        while (index < cleaned.length) {
            val point = cleaned.codePointAt(index)
            budget -= when {
                point < 0x80 -> 1
                point < 0x800 -> 2
                point < 0x10000 -> 3
                else -> 4
            }
            if (budget < 0) break
            result.appendCodePoint(point)
            index += Character.charCount(point)
        }
        return result.toString().trimEnd(' ', '.').ifBlank { "Media" }
    }
}
