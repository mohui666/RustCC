/* Elementary functions. Reduce the argument in round-to-nearest and
   retain a low word through final scaling. Only the final rounding is
   performed in the caller's environment. */
/*@*/
int __rcc_eval_begin(void){
    int old=__rcc_getfp();
    if(old&24576)__rcc_setfp(old&~24576);
    return old;
}
/*@*/
// Exact remainder of a+b after the nearest rounding to s.
double __rcc_sum_error(double a,double b,double s){
    double v=s-a;
    return (a-(s-v))+(b-v);
}
/*@*/
double __rcc_finish_scaled(double h,double l,int e,int env){
    double a,b,s,d,t;
    int negative=h<0;
    if(e<=-1022&&h){
        a=negative?-h:h;
        while(a>=2){a*=0.5;l*=0.5;e++;}
        while(a<1){a*=2;l*=2;e--;}
        if(e< -1075){
            __rcc_setfp(env);
            return ldexp(negative?-1:1,-2200);
        }
        if(e< -1022){
            // Add a normal bias. The final addition now has exactly
            // the spacing of the subnormal interval, with no double rounding.
            b=ldexp(1,-1022-e);
            s=b+a;d=((b-s)+a)+(negative?-l:l);
            __rcc_setfp(env);
            t=negative?-( -s-d):s+d;
            if(d&&t<2*b){__rcc_errno=34;feraiseexcept(48);}
            t=ldexp(fabs(t-b),e);
            return negative?-t:t;
        }
        h=negative?-a:a;
    }
    __rcc_setfp(env);
    if(l)h+=l;
    return e?ldexp(h,e):h;
}
/*@*/
// Exact result lies less than half an ulp above or below x.
double __rcc_tiny_step(double x,int above){
    int mode=fegetround();
    if(above&&(mode==16384||(mode==24576&&x<0)))x=nextup(x);
    if(!above&&(mode==8192||(mode==24576&&x>0)))x=nextdown(x);
    if(fabs(x)<0x1p-1022){__rcc_errno=34;feraiseexcept(48);}
    else if(fabs(x)==__rcc_inf){__rcc_errno=34;feraiseexcept(40);}
    else feraiseexcept(32);
    return x;
}
/*@*/
double __rcc_times_pair(double x,double dx,double y,double dy,double *lo){
    double p=x*y;
    *lo=__rcc_product_error(x,y,p)+(x*dy+y*dx);
    return p;
}
/*@*/
double __rcc_small_product(double x,double a,double b,int env){
    double h,l;
    int e;
    h=__rcc_times_pair(frexp(x,&e)*2,0,a,b,&l);
    return __rcc_finish_scaled(h,l,e-1,env);
}
/*@*/
// x + dx = n*log(2) + j*log(2)/64 + r + dr, |r| <= log(2)/128.
// The table stores 2^(j/64) as a leading value and a signed correction.
double __rcc_exp_core(double x,double dx,int scale,int sub,int neg,int env){
    const double *grid=__rcc_exp_grid;
    double p,r,dr,d,a,da,b,s,q,t,v,u;
    int k,n,j;
    if(x>711||x< -746||(sub&&x< -40)){
        __rcc_setfp(env);
        if(sub&&x<0)return __rcc_tiny_step(-1,1);
        return ldexp(1,x>0?2200:-2200);
    }
    k=(int)(x*0x1.71547652b82fep+6+(x<0?-0.5:0.5));
    n=k>>6;j=2*(k&63);
    p=k*0x1.62e42fefa39efp-7;
    d=(dx-k*0x1.abc9e3b39803fp-62)-__rcc_product_error(k,0x1.62e42fefa39efp-7,p);
    q=x-p;
    r=q+d;dr=__rcc_sum_error(q,d,r);
    // Horner evaluation of the terms through r^9/9!.
    u=r*r;
    t=u*r*(0.16666666666666666+r*(0.041666666666666664+
        r*(0.008333333333333333+r*(0.001388888888888889+
        r*(0.0001984126984126984+r*(0.0000248015873015873+
        r*0.0000027557319223985893))))));
    // Keep r^2/2 and its roundoff separate from the cubic tail.
    v=r+u*0.5;
    d=((r-v)+u*0.5)+(0.5*__rcc_product_error(r,r,u)+t+dr*(1+v+t));
    q=v+d;d=(v-q)+d;
    a=grid[j];da=grid[j+1];
    p=a*q;
    d=__rcc_product_error(a,q,p)+da*(1+q)+a*d;
    if(sub){
        b=-ldexp(1,-n);v=a+b;
        d+=__rcc_sum_error(a,b,v);a=v;
    }
    s=a+p;
    d+=__rcc_sum_error(a,p,s);
    v=s+d;d=__rcc_sum_error(s,d,v);
    return __rcc_finish_scaled(neg?-v:v,neg?-d:d,n+scale,env);
}
/*@*/
double __rcc_exponential(double x,int base,int sub,int scale){
    double p=x,d=0;
    int env;
    if(x!=x||x==__rcc_inf)return x;
    if(x==-__rcc_inf)return sub?-1:0;
    if(!x)return sub?x:ldexp(1,scale);
    if(fabs(x)<(sub&&base?0x1p-120:0x1p-55)){
        if(!sub)return ldexp(__rcc_tiny_step(1,x>0),scale);
        if(!base)return __rcc_tiny_step(x,1);
        env=__rcc_eval_begin();
        if(base==2)return __rcc_small_product(x,0x1.62e42fefa39efp-1,0x1.abc9e3b39803fp-56,env);
        return __rcc_small_product(x,0x1.26bb1bbb55516p+1,-0x1.f48ad494ea3e9p-53,env);
    }
    if(base==2&&fabs(x)<2000&&trunc(x)==x){
        if(sub&&x< -54)return __rcc_tiny_step(-1,1);
        p=ldexp(1,(int)x);
        return sub&&x<1024?p-1:p;
    }
    if(base==10&&x>=0&&x<=22&&trunc(x)==x){
        p=__rcc_ipow(10,0,(long long)x);
        return sub?p-1:p;
    }
    env=__rcc_eval_begin();
    if(fabs(x)<=2000){
        if(base==2)p=__rcc_times_pair(x,0,0x1.62e42fefa39efp-1,0x1.abc9e3b39803fp-56,&d);
        if(base==10)p=__rcc_times_pair(x,0,0x1.26bb1bbb55516p+1,-0x1.f48ad494ea3e9p-53,&d);
    }
    return __rcc_exp_core(p,d,scale,sub,0,env);
}
/*@*/
double __rcc_exp_scaled(double x,int scale){return __rcc_exponential(x,0,0,scale);}
/*@*/
double exp(double x){return __rcc_exp_scaled(x,0);}
/*@*/
double expm1(double x){return __rcc_exponential(x,0,1,0);}
/*@*/
double exp2(double x){return __rcc_exponential(x,2,0,0);}
/*@*/
double exp2m1(double x){return __rcc_exponential(x,2,1,0);}
/*@*/
double exp10(double x){return __rcc_exponential(x,10,0,0);}
/*@*/
double exp10m1(double x){return __rcc_exponential(x,10,1,0);}
/*@*/
// Normalize close to one, then select c = 1 + i/64. The numerator
// in z=(a-c)/(a+c) is exact. Correct its denominator and quotient.
double __rcc_log_pair(double x,double *low){
    const double *grid=__rcc_log_grid;
    double a,c,z,t,q,p,d,den,r,u,h,s;
    int n,i,j;
    a=frexp(x,&n);
    if(a<0x1.6a09e667f3bcdp-1){a+=a;n--;}
    i=(int)((a-1)*64+(a<1?-0.5:0.5));j=(i+19)*2;
    c=1+i*0x1p-6;
    den=a+c;
    z=(a-c)/den;p=z*den;
    d=(((a-c)-p)-__rcc_product_error(z,den,p)-z*__rcc_sum_error(a,c,den))/den;
    t=z*z;
    q=t*(0.333333333333333333+t*(0.2+t*(0.142857142857142857+
        t*(0.111111111111111111+t*0.09090909090909091))));
    d=2*(d/(1-t)+z*q);
    r=2*z;
    u=grid[j];h=u+r;
    d+=grid[j+1]+__rcc_sum_error(u,r,h);
    if(n){
        u=n*0x1.62e42fefa39efp-1;
        d+=__rcc_product_error(n,0x1.62e42fefa39efp-1,u)+n*0x1.abc9e3b39803fp-56;
        s=h+u;d+=__rcc_sum_error(h,u,s);h=s;
    }
    s=h+d;*low=__rcc_sum_error(h,d,s);return s;
}
/*@*/
double __rcc_logarithm(double x,int base,int add){
    double a=x,h,d,correction=0,u,v;
    int env,n;
    if(x!=x||x==__rcc_inf)return x;
    if(x<(add?-1:0))return __rcc_domain();
    if(x==(add?-1:0)){__rcc_errno=34;feraiseexcept(4);return -__rcc_inf;}
    if(add&&!x)return x;
    if(!add&&x==1)return 0;
    if(add&&fabs(x)<(base?0x1p-120:0x1p-55)){
        if(!base)return __rcc_tiny_step(x,0);
        env=__rcc_eval_begin();
        if(base==2)return __rcc_small_product(x,0x1.71547652b82fep0,0x1.777d0ffda0d24p-56,env);
        return __rcc_small_product(x,0x1.bcb7b1526e50ep-2,0x1.95355baaafad3p-57,env);
    }
    env=__rcc_eval_begin();
    if(add&&fabs(x)<0x1p-26){
        h=x;d=(x*x)*(-0.5+x*(0.33333333333333333-0.25*x));
    }else{
        if(add){
            a=1+x;
            correction=__rcc_sum_error(1,x,a)/a;
        }
        if(base==2&&!correction&&frexp(a,&n)==0.5){
            __rcc_setfp(env);
            return n-1;
        }
        h=__rcc_log_pair(a,&d);
        d+=correction;
    }
    if(base){
        u=base==2?0x1.71547652b82fep0:0x1.bcb7b1526e50ep-2;
        v=base==2?0x1.777d0ffda0d24p-56:0x1.95355baaafad3p-57;
        h=__rcc_times_pair(h,d,u,v,&d);
        if(base==10&&!correction&&h>=1&&h<=22&&trunc(h)==h&&__rcc_ipow(10,0,(int)h)==a)d=0;
    }
    return __rcc_finish_scaled(h,d,0,env);
}
/*@*/
double log(double x){return __rcc_logarithm(x,0,0);}
/*@*/
double log2(double x){return __rcc_logarithm(x,2,0);}
/*@*/
double log10(double x){return __rcc_logarithm(x,10,0);}
/*@*/
double log1p(double x){return __rcc_logarithm(x,0,1);}
/*@*/
double logp1(double x){return log1p(x);}
/*@*/
double log2p1(double x){return __rcc_logarithm(x,2,1);}
/*@*/
double log10p1(double x){return __rcc_logarithm(x,10,1);}
/*@*/
double pow(double x,double y){
    double a=fabs(x),b=fabs(y),h,d,p;
    int env;
    if(!y||x==1)return 1;
    if(x!=x||y!=y)return x+y;
    if(b==__rcc_inf)return a==1?1:(a>1)==(y>0)?__rcc_inf:0;
    if(b<0x1p63&&trunc(y)==y)return __rcc_ipow(x,0,(long long)y);
    if(!a){if(y<0){__rcc_errno=34;feraiseexcept(4);return __rcc_inf;}return 0;}
    if(a==__rcc_inf)return y>0?a:0;
    if(b>=0x1p63)return a==1?1:ldexp(1,(a>1)==(y>0)?2200:-2200);
    if(x<0)return __rcc_domain();
    if(y==0.5)return sqrt(x);
    if(b<0x1p-70)return __rcc_tiny_step(1,(x>1)==(y>0));
    env=__rcc_eval_begin();
    h=__rcc_log_pair(x,&d);
    p=__rcc_times_pair(h,d,y,0,&d);
    return __rcc_exp_core(p,d,0,0,0,env);
}
/*@*/
// A binary rational has an exact nth root only if its exponent is
// divisible by n and its odd significand is an integer nth power.
double __rcc_exact_root(double a,long long n){
    int e,i;
    unsigned long m=__rcc_sig(a,&e),l,h,t,k;
    while(!(m&1)){m>>=1;e++;}
    if(e%n)return 0;
    if(m==1)return ldexp(1,(int)(e/n));
    if(n<0||n>33)return 0;
    l=3;h=1UL<<((52+n)/n);
    while(l<=h){
        t=(l+h)>>1;k=m;
        for(i=0;i<n&&k%t==0;i++)k/=t;
        if(i==n&&k==1)return ldexp((double)t,(int)(e/n));
        k=m;
        for(i=0;i<n&&k;i++)k/=t;
        if(k)l=t+1;else h=t-1;
    }
    return 0;
}
/*@*/
double rootn(double x,long long n){
    double a=fabs(x),h,d,q,t,b,db;
    int env,neg;
    if(!n||(x<0&&!(n&1)))return __rcc_domain();
    if(x!=x||a==1)return x;
    if(n==1||n==-1)return pown(x,n);
    if(!a||a==__rcc_inf)return pown((n&1)?x:a,n);
    if(n==2)return sqrt(a);
    h=__rcc_exact_root(a,n);
    if(h)return copysign(h,x);
    neg=x<0;
    env=__rcc_eval_begin();
    b=(double)n;db=((double)(n>>32)*0x1p32-b)+(unsigned)n;
    h=__rcc_log_pair(a,&d);
    q=h/b;t=q*b;
    d=(((h-t)-__rcc_product_error(q,b,t))+d-q*db)/b;
    return __rcc_exp_core(q,d,0,0,neg,env);
}
/*@*/
double compoundn(double x,long long n){
    double a,d;
    int env;
    if(x< -1)return __rcc_domain();
    if(!n||!x)return 1;
    if(x==__rcc_inf||x!=x)return pown(x,n);
    if(n==1)return 1+x;
    if(fabs(x)<0x1p-123)return __rcc_tiny_step(1,(x>0)==(n>0));
    env=__rcc_eval_begin();
    if(fabs(x)<0x1p-20&&(n>0x10000000LL||n< -0x10000000LL)){
        // Repeated squaring can amplify even the low part of 1+x.
        // Evaluate n*log1p(x) directly with a split integer multiplier.
        double b=(double)n,db=((double)(n>>32)*0x1p32-b)+(unsigned)n;
        d=(x*x)*(-0.5+x*(0.33333333333333333+x*(-0.25+x*0.2)));
        a=__rcc_times_pair(x,d,b,db,&d);
        return __rcc_exp_core(a,d,0,0,0,env);
    }
    a=1+x;d=__rcc_sum_error(1,x,a);
    __rcc_setfp(env);
    return __rcc_ipow(a,d,n);
}
/*@*/
// Square root with a low part obtained from the exact product residual.
double __rcc_sqrt_pair(double x,double dx,double *low){
    double h=sqrt(x),t=h*h;
    *low=(((x-t)-__rcc_product_error(h,h,t))+dx)/(2*h);
    return h;
}
/*@*/
double cbrt(double x){return rootn(x,3);}
/*@*/
double rsqrt(double x){
    double u,h,l,r,p;
    int env,e;
    if(!x){__rcc_errno=34;feraiseexcept(4);return copysign(__rcc_inf,x);}
    if(x<0)return __rcc_domain();
    if(x==__rcc_inf)return 0;
    if(x!=x)return x;
    env=__rcc_eval_begin();
    u=frexp(x,&e);
    if(e&1){u+=u;e--;}
    h=__rcc_sqrt_pair(u,0,&l);
    r=1/h;p=r*h;
    l=(((1-p)-__rcc_product_error(r,h,p))-r*l)/h;
    return __rcc_finish_scaled(r,l,-e/2,env);
}
/*@*/
double hypot(double x,double y){
    double a=fabs(x),b=fabs(y),u,v,p,q,s,d,h;
    int e,f,env;
    if(a==__rcc_inf||b==__rcc_inf)return __rcc_inf;
    if(a!=a||b!=b)return x+y;
    if(a<b){u=a;a=b;b=u;}
    if(!b)return a;
    u=frexp(a,&e);v=frexp(b,&f);
    if(e-f>32)return __rcc_tiny_step(a,1);
    env=__rcc_eval_begin();
    v=ldexp(v,f-e);
    p=u*u;q=v*v;s=p+q;
    d=__rcc_product_error(u,u,p)+__rcc_product_error(v,v,q)+__rcc_sum_error(p,q,s);
    h=__rcc_sqrt_pair(s,d,&d);
    return __rcc_finish_scaled(h,d,e,env);
}
