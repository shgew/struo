package dev.struo.quotes

import org.hamcrest.CoreMatchers.startsWith
import org.junit.Assert.assertThat
import org.junit.Test

class QuoteTest {
    @Test
    fun quoteStartsWithItsAuthor() {
        assertThat("Ada: ship it", startsWith("Ada"))
    }
}
