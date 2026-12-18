x=12345
xs=[]
for i in range(3000000):
    x=(x*1103515245+12345)%2147483648
    xs.append(x)
s=sorted(xs)
print(s[0])
print(s[1500000])
