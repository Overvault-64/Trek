package dev.trek.mobile.model

/** Whether the demo is on, kept across launches. */
interface DemoFlag {
    var on: Boolean

    class InMemory(override var on: Boolean = false) : DemoFlag
}
