def squares(count):
    items = []
    i = 0
    while i < count:
        items.append(i * i)
        i = i + 1
    return items

def total(items):
    sum = 0
    i = 0
    while i < len(items):
        sum = sum + items[i]
        i = i + 1
    return sum

print(total(squares(300000)))
