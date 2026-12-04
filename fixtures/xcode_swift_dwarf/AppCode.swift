import Shared

func appValue() -> Int {
    let value = sharedValue()
    return value + 1
}
