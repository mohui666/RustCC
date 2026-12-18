/* Bit-precise integers use little-endian base-2^32 digits padded to
   whole 64-bit words. A negative type descriptor denotes a signed value.
   Trim every result to its declared width and sign extend the padding.
   Division estimates each quotient digit from a normalized leading pair,
   checks the next digit, then adds the divisor back on a final borrow. */
/*@*/
unsigned __rcc_wide_bits(long type){return type<0?-type:type;}
/*@*/
unsigned __rcc_wide_count(long type){return ((__rcc_wide_bits(type)-1)/64+1)*2;}
/*@*/
unsigned *__rcc_wide_trim(unsigned *d,long type){
    unsigned bits=__rcc_wide_bits(type),k=(bits-1)>>5;
    unsigned mask=~0U>>(-bits&31),x=d[k]&mask;
    unsigned sign=type<0&&x>(mask>>1)?~0U:0;
    d[k]=x|(sign&~mask);
    if(!(k&1))d[k+1]=sign;
    return d;
}
/*@*/
void __rcc_wide_neg(unsigned *d,unsigned n){
    unsigned i;
    unsigned long carry=1;
    for(i=0;i<n;i++){
        carry+=~d[i];
        d[i]=carry;carry>>=32;
    }
}
/*@*/
unsigned *__rcc_wide_cast(unsigned long v,long from,long to,unsigned *d){
    unsigned n=__rcc_wide_count(to),i,sign;
    if(!from){
        int exp=(int)(v>>52&2047)-1023;
        unsigned long sig=(v&0xfffffffffffffUL)|0x10000000000000UL;
        for(i=0;i<n;i++){
            long shift=(long)i*32+52-exp;
            d[i]=shift>52||shift<=-32?0:shift<0?sig<<-shift:sig>>shift;
        }
        if(v>>63)__rcc_wide_neg(d,n);
    }else if(__rcc_wide_bits(from)<=64){
        d[0]=v;d[1]=v>>32;
        sign=from<0&&(long)v<0?~0U:0;
        for(i=2;i<n;i++)d[i]=sign;
    }else{
        const unsigned *a=(const unsigned *)v;
        unsigned m=__rcc_wide_count(from);
        if(m>n)m=n;
        for(i=0;i<m;i++)d[i]=a[i];
        if(__rcc_wide_bits(from)<=__rcc_wide_bits(to)){
            __rcc_wide_trim(d,from);
            sign=from<0&&d[m-1]>>31?~0U:0;
            for(;i<n;i++)d[i]=sign;
        }
    }
    return __rcc_wide_trim(d,to);
}
/*@*/
int __rcc_wide_cmp(const unsigned *a,const unsigned *b,long type){
    unsigned i=__rcc_wide_count(type);
    if(type<0&&((a[i-1]^b[i-1])>>31))return a[i-1]>>31?-1:1;
    while(i){--i;if(a[i]!=b[i])return a[i]<b[i]?-1:1;}
    return 0;
}
/*@*/
int __rcc_wide_truth(const unsigned *a,long type){
    unsigned i=__rcc_wide_count(type);
    while(i)if(a[--i])return 1;
    return 0;
}
/*@*/
void __rcc_wide_shift(const unsigned *a,unsigned long count,unsigned n,int right,unsigned fill,unsigned *d){
    unsigned s=count&31,i,k=count/32>=n?n:count/32;
    if(right){
        for(i=0;i<n;i++){
            unsigned v=i+k<n?a[i+k]:fill;
            if(s)v=(v>>s)|((i+k+1<n?a[i+k+1]:fill)<<(32-s));
            d[i]=v;
        }
    }else{
        for(i=0;i<n;i++){
            unsigned v=i>=k?a[i-k]<<s:0;
            if(s&&i>k)v|=a[i-k-1]>>(32-s);
            d[i]=v;
        }
    }
}
/*@*/
void __rcc_wide_mul(const unsigned *a,const unsigned *b,unsigned n,unsigned *d){
    unsigned i,j,m=n;
    while(m&&!a[m-1])m--;
    for(i=0;i<n;i++)d[i]=0;
    for(i=0;i<m;i++){
        unsigned long carry=0;
        if(!a[i])continue;
        for(j=0;j<n-i;j++){
            carry+=(unsigned long)a[i]*b[j]+d[i+j];
            d[i+j]=carry;carry>>=32;
        }
    }
}
/*@*/
void __rcc_wide_div(const unsigned *a,const unsigned *b,long type,int rem,unsigned *d){
    unsigned n=__rcc_wide_count(type),i,j,m=n,used=n,s=0;
    int neg_a=type<0&&(a[n-1]>>31),neg_b=type<0&&(b[n-1]>>31);
    unsigned x[n+1],y[n];
    unsigned long carry,r;
    for(i=0;i<n;i++){x[i]=a[i];y[i]=b[i];d[i]=0;}
    x[n]=0;
    if(neg_a)__rcc_wide_neg(x,n);
    if(neg_b)__rcc_wide_neg(y,n);
    while(m&&!y[m-1])m--;
    if(!m)return;
    while(used&&!x[used-1])used--;
    if(m==1){
        carry=0;
        for(i=used;i;){
            --i;carry=(carry<<32)|x[i];
            d[i]=carry/y[0];carry-=(unsigned long)d[i]*y[0];
        }
        if(rem){d[0]=carry;for(i=1;i<used;i++)d[i]=0;}
    }else if(used<m){
        if(rem)for(i=0;i<used;i++)d[i]=x[i];
    }else{
        s=__rcc_leading_zeros(y[m-1])-32;
        if(s){
            for(i=used;i;i--)x[i]=(x[i]<<s)|(x[i-1]>>(32-s));
            x[0]<<=s;
            for(i=m-1;i;i--)y[i]=(y[i]<<s)|(y[i-1]>>(32-s));
            y[0]<<=s;
        }
        for(j=used-m+1;j;){
            unsigned long pair,q,borrow=0;
            --j;
            pair=((unsigned long)x[j+m]<<32)|x[j+m-1];
            q=x[j+m]==y[m-1]?0xffffffffUL:pair/y[m-1];
            r=pair-q*y[m-1];
            while(r<=0xffffffffUL&&q*y[m-2]>((r<<32)|x[j+m-2])){
                --q;r+=y[m-1];
            }
            for(i=0;i<m;i++){
                unsigned long product=q*y[i]+borrow;
                unsigned long v=(unsigned long)x[j+i]-(unsigned)product;
                x[j+i]=v;
                borrow=(product>>32)+(v>>63);
            }
            if(x[j+m]<borrow){
                --q;carry=0;
                for(i=0;i<m;i++){
                    carry+=(unsigned long)x[j+i]+y[i];
                    x[j+i]=carry;carry>>=32;
                }
            }
            d[j]=q;
        }
        if(rem){
            for(i=m;i<n;i++)x[i]=0;
            __rcc_wide_shift(x,s,n,1,0,d);
        }
    }
    if(rem?neg_a:neg_a!=neg_b)__rcc_wide_neg(d,n);
}
/*@*/
unsigned *__rcc_wide_eval(const unsigned *a,unsigned long rhs,long type,int op,unsigned *d){
    const unsigned *b=(const unsigned *)rhs;
    unsigned i,n=__rcc_wide_count(type);
    if(op==0||op==1){
        unsigned long carry=op;
        for(i=0;i<n;i++){
            carry+=(unsigned long)a[i]+(op?~b[i]:b[i]);
            d[i]=carry;carry>>=32;
        }
    }else if(op==2)__rcc_wide_mul(a,b,n,d);
    else if(op==3||op==4)__rcc_wide_div(a,b,type,op==4,d);
    else if(op>=5&&op<=7){
        for(i=0;i<n;i++)d[i]=op==5?a[i]&b[i]:op==6?a[i]|b[i]:a[i]^b[i];
    }else if(op==8||op==9){
        unsigned fill=type<0&&(a[n-1]>>31)?~0U:0;
        __rcc_wide_shift(a,rhs,n,op==9,fill,d);
    }else if(op==10){
        for(i=0;i<n;i++)d[i]=a[i];
        __rcc_wide_neg(d,n);
    }else for(i=0;i<n;i++)d[i]=~a[i];
    return __rcc_wide_trim(d,type);
}
/*@*/
unsigned long __rcc_wide_float(const unsigned *a,long type,int precision){
    unsigned n=__rcc_wide_count(type),m=n,i,exp,skip;
    int neg=type<0&&(a[n-1]>>31),guard=0,sticky=0;
    unsigned x[n];
    unsigned long sig=0,sign=(unsigned long)neg<<(precision==24?31:63);
    unsigned bias=precision==24?127:1023;
    for(i=0;i<n;i++)x[i]=a[i];
    if(neg)__rcc_wide_neg(x,n);
    while(m&&!x[m-1])--m;
    if(!m)return 0;
    exp=m*32-1;
    while(!(x[exp>>5]>>(exp&31)))--exp;
    skip=exp+1>precision?exp+1-precision:0;
    for(i=exp+1;i>skip;){
        --i;sig=(sig<<1)|(x[i>>5]>>(i&31)&1);
    }
    if(skip){
        i=skip-1;
        guard=x[i>>5]>>(i&31)&1;
        sticky=(x[i>>5]&((1U<<(i&31))-1))!=0;
        i>>=5;
        while(i&&!sticky)sticky=x[--i]!=0;
        if(__rcc_round_up(neg,guard,sticky,sig&1))++sig;
        if(sig>>precision){sig>>=1;++exp;}
    }else sig<<=precision-1-exp;
    if(exp>bias){
        unsigned long inf=(unsigned long)(2*bias+1)<<(precision-1);
        feraiseexcept(40);
        return sign|(__rcc_round_up(neg,1,1,1)?inf:inf-1);
    }
    if(guard||sticky)feraiseexcept(32);
    return sign|(((unsigned long)(exp+bias-1)<<(precision-1))+sig);
}
/*@*/
void __rcc_wide_extend(unsigned *d,long type,unsigned bits){
    unsigned m=(bits-1)/64*2+2,n=__rcc_wide_count(type),i;
    unsigned sign;
    __rcc_wide_trim(d,type<0?-(long)bits:(long)bits);
    sign=type<0&&d[m-1]>>31?~0U:0;
    for(i=m;i<n;i++)d[i]=sign;
}
/*@*/
unsigned *__rcc_wide_field(const unsigned *a,long type,unsigned start,unsigned bits,unsigned *d){
    __rcc_wide_shift(a,start,__rcc_wide_count(type),1,0,d);
    __rcc_wide_extend(d,type,bits);
    return d;
}
/*@*/
unsigned *__rcc_wide_store(unsigned *a,const unsigned *v,long type,unsigned start,unsigned bits,unsigned *d){
    unsigned n=__rcc_wide_count(type),i,done=0;
    for(i=0;i<n;i++)d[i]=v[i];
    __rcc_wide_extend(d,type,bits);
    while(done<bits){
        unsigned slot=start>>5,offset=start&31,src=done>>5,k=done&31;
        unsigned take=32-offset,mask,value=d[src]>>k;
        if(take>bits-done)take=bits-done;
        if(k&&take>32-k)value|=d[src+1]<<(32-k);
        mask=(~0U>>(32-take))<<offset;
        a[slot]=(a[slot]&~mask)|((value<<offset)&mask);
        start+=take;done+=take;
    }
    return d;
}
/*@*/
unsigned long __rcc_wide_bits_op(const unsigned *a,long type,int op,unsigned *d){
    unsigned n=__rcc_wide_count(type),width=type,i,count=0,high=0;
    if(op<8){
        unsigned remaining=width,offset=0;
        while(remaining){
            int right=op&2;
            unsigned j=right?offset/32:(remaining-1)/32;
            unsigned k=right?(remaining>32?32:remaining):remaining-32*j;
            unsigned x=a[j]&(~0U>>(32-k));
            if(op==1||op==3||op==4||op==6)x^=~0U>>(32-k);
            if(x)return offset+(right?63-__rcc_leading_zeros(x&-x):__rcc_leading_zeros(x)+k-64)+(op>=4);
            remaining-=k;offset+=k;
        }
        return op<4?width:0;
    }
    for(i=0;i<n;i++){
        unsigned x=a[i];
        if(x)high=i*32+64-__rcc_leading_zeros(x);
        if(op!=11&&op!=12)while(x){count++;x&=x-1;}
    }
    if(op==8)return width-count;
    if(op==9)return count;
    if(op==10)return count==1;
    if(op==11)return high;
    for(i=0;i<n;i++)d[i]=0;
    if(op==12&&!high)return (unsigned long)d;
    if(op==12||count==1)--high;
    if(high<width)d[high/32]=1U<<(high&31);
    return (unsigned long)d;
}
