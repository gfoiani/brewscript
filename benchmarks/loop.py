def count_primes(limit):
    found = 0
    n = 2
    while n < limit:
        divisor = 2
        prime = True
        while prime and divisor * divisor <= n:
            if n % divisor == 0:
                prime = False
            divisor = divisor + 1
        if prime:
            found = found + 1
        n = n + 1
    return found

print(count_primes(30000))
