def build(count):
    result = ""
    i = 0
    while i < count:
        if i % 7 == 0:
            result = result + "a"
        else:
            result = result + "b"
        i = i + 1
    return result

def count(source, wanted):
    found = 0
    i = 0
    while i < len(source):
        if source[i] == wanted:
            found = found + 1
        i = i + 1
    return found

print(count(build(300000), "a"))
