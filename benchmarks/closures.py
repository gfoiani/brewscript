def new_tap():
    pints = 0
    def fill(amount):
        nonlocal pints
        pints = pints + amount
        return pints
    return fill

def run(taps):
    total = 0
    i = 0
    while i < taps:
        tap = new_tap()
        tap(1)
        tap(2)
        total = total + tap(3)
        i = i + 1
    return total

print(run(50000))
