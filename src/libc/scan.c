/* All scanf entry points share a lazy one-character lookahead. ch = -2
   means nothing has been read, -1 is EOF. The caller owns the stream lock.
   A field stops at the longest prefix of a matching sequence. A partial
   exponent, radix prefix or special value is consumed but fails to match. */
struct __scanner {
    FILE *file;
    const char *s;
    const wchar_t *ws;
    int wide,ch;
    size_t n;
};
/*@*/
int __rcc_peek(struct __scanner *p){
    char b;
    FILE *f;
    if(p->ch!=-2)return p->ch;
    f=p->file;
    if(f){
        if(p->wide)p->ch=__rcc_unlocked_fgetwc(f);
        else if(!f->push&&f->pos<f->end)p->ch=(unsigned char)f->buffer[f->pos++];
        else p->ch=__rcc_input(f,&b,1)?(unsigned char)b:-1;
    }else if(p->wide)p->ch=*p->ws?*p->ws++:-1;
    else p->ch=*p->s?(unsigned char)*p->s++:-1;
    return p->ch;
}
/*@*/
void __rcc_skip_space(struct __scanner *p){
    int ch;
    while((ch=__rcc_peek(p))>=0&&(p->wide?iswspace(ch):isspace(ch))){
        p->ch=-2;p->n++;
    }
}
/*@*/
void __rcc_scan_store(void *out,int wide,unsigned long v){
    if(wide==1)*(unsigned long *)out=v;
    else if(wide==-2)*(unsigned char *)out=v;
    else if(wide<0)*(unsigned short *)out=v;
    else *(unsigned *)out=v;
}
/*@*/
int __rcc_scan_integer(struct __scanner *p,size_t width,int c,int wide,void *out){
    int base=c=='b'||c=='B'?2:c=='o'?8:c=='x'||c=='X'||c=='p'?16:c=='i'?0:10;
    int ch=__rcc_peek(p),negative=ch=='-',d,have=0;
    unsigned long v=0;
    if(negative||ch=='+'){
        p->ch=-2;p->n++;if(!--width)return 0;
        ch=__rcc_peek(p);
    }
    if(ch=='0'){
        have=1;p->ch=-2;p->n++;width--;
        if(width&&(!base||base==16||base==2)){
            ch=__rcc_peek(p)|32;
            if((ch=='x'&&(!base||base==16))||(ch=='b'&&(!base||base==2))){
                base=ch=='x'?16:2;
                have=0;p->ch=-2;p->n++;width--;
            }
        }
        if(!base)base=8;
    }else if(!base)base=10;
    while(width){
        ch=__rcc_peek(p);
        if((unsigned)(ch-'0')<10)d=ch-'0';
        else if((unsigned)((ch|32)-'a')<6)d=(ch|32)-'a'+10;
        else break;
        if(d>=base)break;
        v=v*base+d;have=1;
        p->ch=-2;p->n++;width--;
    }
    if(have&&out)__rcc_scan_store(out,c=='p'?1:wide,negative?-v:v);
    return have;
}
/*@*/
int __rcc_scan_float(struct __scanner *p,size_t width,int wide,void *out){
    char local[128],*buf=local,*next,*end;
    size_t cap=sizeof local,i=0,k,sign=0;
    int ch,hex=0,point=0,digits=0,exponent=0,special=0,ok;
    double r;
    while(i<width&&(ch=__rcc_peek(p))>=0){
        if(ch>127)break;
        k=i-sign;
        if(!i&&(ch=='+'||ch=='-'))sign=1;
        else if(!k&&((ch|32)=='i'||(ch|32)=='n'))special=ch|32;
        else if(special=='i'){
            if(k>=8||(ch|32)!="infinity"[k])break;
        }else if(special=='n'){
            if(k<3){if((ch|32)!="nan"[k])break;}
            else if(k==3){if(ch!='(')break;}
            else if(buf[i-1]==')'||(!isalnum(ch)&&ch!='_'&&ch!=')'))break;
        }else if(k==1&&buf[sign]=='0'&&(ch|32)=='x'){hex=1;digits=0;}
        else if(exponent){
            if(!isdigit(ch)&&!(exponent==1&&(ch=='-'||ch=='+')))break;
            exponent=2;
        }else if(ch=='.'&&!point)point=1;
        else if(hex?isxdigit(ch):isdigit(ch))digits=1;
        else if(digits&&(ch|32)==(hex?'p':'e'))exponent=1;
        else break;
        if(i+1==cap){
            next=cap>~0UL/2?0:buf==local?malloc(cap*2):realloc(buf,cap*2);
            if(!next){if(buf!=local)free(buf);return -1;}
            if(buf==local)memcpy(next,local,i);
            buf=next;cap*=2;
        }
        buf[i++]=ch;p->ch=-2;p->n++;
    }
    buf[i]=0;
    r=__rcc_read_float(buf,&end,!wide);
    ok=i&&end==buf+i;
    if(buf!=local)free(buf);
    if(ok&&out){if(wide)*(double *)out=r;else *(float *)out=r;}
    return ok;
}
/*@*/
int __rcc_scan_set(const char *s,const char *end,const wchar_t *wide,int ch){
    const char *start=s;
    int first,last;
    while(s<end){
        first=wide?wide[s-start]:(unsigned char)*s;
        if(first==ch)return 1;
        s++;
        if(end-s>=2&&*s=='-'){
            s++;
            last=wide?wide[s-start]:(unsigned char)*s;
            if(first<=ch&&ch<=last)return 1;
            s++;
        }
    }
    return 0;
}
/*@*/
int __rcc_scan_text(struct __scanner *p,size_t width,int c,int wide,void *out,const char *set,const char *end,const wchar_t *wset,int negate){
    size_t i=0,bytes=0,units;
    mbstate_t state=0;
    wchar_t wc;
    char b,*dst=out;
    int ch;
    while(i<width&&(ch=__rcc_peek(p))>=0){
        if(c=='s'&&(p->wide?iswspace(ch):isspace(ch)))break;
        if(c=='['&&__rcc_scan_set(set,end,wset,ch)==negate)break;
        p->n++;p->ch=-2;
        wc=ch;
        if(wide==1&&!p->wide){
            b=ch;units=__rcc_decode(&wc,&b,1,&state,__rcc_utf8);
            if(units==(size_t)-2)continue;
            if(units==(size_t)-1)return -1;
        }
        if(out){
            if(wide==1)((wchar_t *)out)[i]=wc;
            else if(p->wide){
                units=__rcc_encode(dst+bytes,wc,__rcc_utf8);
                if(units==(size_t)-1)return -1;
                bytes+=units;
            }else dst[bytes++]=ch;
        }
        i++;
    }
    if(state){__rcc_errno=84;return -1;}
    if(c=='c'&&i<width)return -1;
    if(!i)return 0;
    if(out&&c!='c'){if(wide==1)((wchar_t *)out)[i]=0;else dst[bytes]=0;}
    return 1;
}
/*@*/
int __rcc_unlocked_scan(FILE *file,const char *str,const char *fmt,va_list ap,const wchar_t *wstr,const wchar_t *wfmt){
    struct __scanner p={file,str,wstr,wfmt!=0,-2,0};
    int ch,count=0,converted=0,suppress,wide,c,negate=0,ok,d;
    size_t width;
    const char *start=fmt,*set=0;
    const wchar_t *wset=0;
    void *out;
    if(file&&!file->orientation)file->orientation=-1;
    while(*fmt){
        if(isspace(*fmt)){
            do{fmt++;}while(isspace(*fmt));
            __rcc_skip_space(&p);continue;
        }
        if(*fmt!='%'||fmt[1]=='%'){
            if(*fmt=='%'){fmt++;__rcc_skip_space(&p);}
            ch=__rcc_peek(&p);
            if(ch<0)goto input_failure;
            if((wfmt?wfmt[fmt-start]:(unsigned char)*fmt)!=ch)break;
            fmt++;p.ch=-2;p.n++;continue;
        }
        fmt++;suppress=*fmt=='*';if(suppress)fmt++;
        width=0;
        while(isdigit(*fmt)){
            d=*fmt++-'0';
            width=width>(~0UL-d)/10?~0UL:width*10+d;
        }
        wide=0;
        if(*fmt=='w'){fmt++;wide=__rcc_width(&fmt);if(wide==-3)break;}
        else if(*fmt=='h'){wide=-1;fmt++;if(*fmt=='h'){wide=-2;fmt++;}}
        else if(*fmt&&strchr("lLjzt",*fmt)){wide=1;if(*fmt=='l'&&fmt[1]=='l')fmt++;fmt++;}
        if(!*fmt)break;
        c=*fmt++;
        out=0;if(!suppress){out=*(void **)ap;ap-=8;}
        if(c=='n'){
            if(out)__rcc_scan_store(out,wide,p.n);
            converted=1;continue;
        }
        if(c!='c'&&c!='[')__rcc_skip_space(&p);
        if(__rcc_peek(&p)<0)goto input_failure;
        if(!width)width=c=='c'?1:~0UL;
        if(c=='['){
            negate=*fmt=='^';if(negate)fmt++;
            set=fmt;
            if(wfmt)wset=wfmt+(fmt-start);
            if(*fmt==']')fmt++;
            while(*fmt&&*fmt!=']')fmt++;
            if(!*fmt)break;
            fmt++;
        }
        if(c=='c'||c=='s'||c=='[')ok=__rcc_scan_text(&p,width,c,wide,out,set,fmt-1,wset,negate);
        else if(strchr("aAfFeEgG",c))ok=__rcc_scan_float(&p,width,wide,out);
        else ok=__rcc_scan_integer(&p,width,c,wide,out);
        if(ok<0)goto input_failure;
        if(!ok)break;
        converted=1;if(!suppress)count++;
    }
    goto finish;
input_failure:
    if(!converted)count=-1;
finish:
    if(file&&p.ch>=0){
        if(wfmt)__rcc_unlocked_ungetwc(p.ch,file);
        else __rcc_unlocked_ungetc(p.ch,file);
    }
    return count;
}
/*@*/
int __scan(FILE *file,const char *str,const char *fmt,va_list ap,const wchar_t *wstr,const wchar_t *wfmt){
    int result;__rcc_flock(file);
    result=__rcc_unlocked_scan(file,str,fmt,ap,wstr,wfmt);
    __rcc_funlock(file);return result;
}
/*@*/
int scanf(const char *fmt,...){return __scan(&__in,0,fmt,__rcc_va(),0,0);}
/*@*/
int sscanf(const char *s,const char *fmt,...){return __scan(0,s,fmt,__rcc_va(),0,0);}
/*@*/
int fscanf(FILE *f,const char *fmt,...){return __scan(f,0,fmt,__rcc_va(),0,0);}
/*@*/
int vscanf(const char *fmt,va_list ap){return __scan(&__in,0,fmt,ap,0,0);}
/*@*/
int vsscanf(const char *s,const char *fmt,va_list ap){return __scan(0,s,fmt,ap,0,0);}
/*@*/
int vfscanf(FILE *f,const char *fmt,va_list ap){return __scan(f,0,fmt,ap,0,0);}
/*@*/
int __rcc_unlocked_wscan(FILE *f,const wchar_t *s,const wchar_t *fmt,va_list ap){
    int n;char local[128],*format;size_t i,len;
    if(f&&__rcc_unlocked_fwide(f,1)<0)return -1;
    len=wcslen(fmt);
    format=len<sizeof local?local:malloc(len+1);
    if(!format)return -1;
    for(i=0;fmt[i];i++)format[i]=(unsigned)fmt[i]<128?fmt[i]:iswspace(fmt[i])?32:127;
    format[i]=0;
    n=__rcc_unlocked_scan(f,0,format,ap,s,fmt);
    if(format!=local)free(format);
    return n;
}
/*@*/
int __rcc_wscan(FILE *f,const wchar_t *s,const wchar_t *fmt,va_list ap){
    int result;__rcc_flock(f);
    result=__rcc_unlocked_wscan(f,s,fmt,ap);
    __rcc_funlock(f);return result;
}
/*@*/
int fwscanf(FILE *f,const wchar_t *fmt,...){return __rcc_wscan(f,0,fmt,__rcc_va());}
/*@*/
int wscanf(const wchar_t *fmt,...){return __rcc_wscan(&__in,0,fmt,__rcc_va());}
/*@*/
int swscanf(const wchar_t *s,const wchar_t *fmt,...){return __rcc_wscan(0,s,fmt,__rcc_va());}
/*@*/
int vfwscanf(FILE *f,const wchar_t *fmt,va_list ap){return __rcc_wscan(f,0,fmt,ap);}
/*@*/
int vwscanf(const wchar_t *fmt,va_list ap){return __rcc_wscan(&__in,0,fmt,ap);}
/*@*/
int vswscanf(const wchar_t *s,const wchar_t *fmt,va_list ap){return __rcc_wscan(0,s,fmt,ap);}
