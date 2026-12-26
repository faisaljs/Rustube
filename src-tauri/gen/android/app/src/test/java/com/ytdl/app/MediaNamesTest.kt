package com.ytdl.app

import org.junit.Assert.*
import org.junit.Test

class MediaNamesTest {
    @Test fun publicationNameIsSafeAndFitsMediaStore() {
        for (original in listOf(
            "a" + "𝑨".repeat(120),
            "𠀋".repeat(70),
            "例".repeat(100),
            "abc\uD888",
            "test / ../../movie",
            "Title | \u0000?",
            "..."
        )) {
            val name = MediaNames.stem(original)
            assertEquals(name, String(name.toByteArray(), Charsets.UTF_8))
            assertTrue(name.toByteArray().size <= 168)
            assertFalse(name.isBlank() || name.startsWith(".") || name.contains("/"))
        }
    }

    @Test fun normalTitlesStayReadable() {
        assertEquals("Media", MediaNames.stem("..."))
        assertEquals("Café 123", MediaNames.stem("Café 𝟙𝟚𝟛"))
        assertEquals("नमस्ते", MediaNames.stem("नमस्ते"))
    }
}
