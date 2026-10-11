class P:
    __slots__=("x","y")
    def __init__(self,x,y):
        self.x=x
        self.y=y
def step(p):
    return P(p.x+p.y,p.y+1)
p=P(0,1)
for i in range(5000000):
    p=step(p)
print(p.x)
