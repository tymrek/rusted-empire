import struct,sys
def parse(b):
    p=11
    hdr=struct.unpack_from("<8I",b,p);p+=32
    w,h,size,nc,ls,no=hdr[1:7]
    d={}
    d['date'],=struct.unpack_from("<q",b,p);p+=8
    d['flags']=b[p:p+3];p+=3
    d['win'],=struct.unpack_from("<i",b,p);p+=4
    d['mv']=b[p];p+=1
    d['us'],d['cs']=struct.unpack_from("<ii",b,p);p+=8
    d['real']=b[p:p+2*size];p+=2*size
    d['comp']=b[p:p+9*size];p+=9*size
    d['user']=b[p:p+9*size];p+=9*size
    cities=[];
    for i in range(nc):
        loc,=struct.unpack_from("<i",b,p);own=b[p+4];work,=struct.unpack_from("<q",b,p+5);prod=b[p+13];fn=struct.unpack_from("<9q",b,p+14);p+=14+72
        cities.append((loc,own,work,prod,fn))
    d['cities']=cities
    objs=[]
    for i in range(ls):
        objs.append(struct.unpack_from("<iiiqiiii",b,p));p+=36
    d['objs']=objs
    return d,(w,h)
a,(w,h)=parse(open("run_c/out.sav","rb").read()); b,_=parse(open("run_rs/out.sav","rb").read())
for k in a:
    if a[k]!=b[k]:
        print("DIFF",k)
        if k in("objs","cities"):
            for i,(x,y) in enumerate(zip(a[k],b[k])):
                if x!=y: print(" ",i,"C:",x,"RS:",y)
        elif k in("comp","user"):
            n=0
            for i in range(0,len(a[k]),9):
                if a[k][i:i+9]!=b[k][i:i+9]:
                    n+=1
                    if n<6: print("  cell",i//9,(i//9)//w,(i//9)%w,a[k][i:i+9],b[k][i:i+9])
            print("  ncells",n)
        else: print(a[k],b[k])
