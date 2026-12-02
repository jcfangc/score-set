#![forbid(unsafe_code)]

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{format_ident, quote};
use syn::{
    Expr, Path, Token, parse::Parse, parse::ParseStream, parse_macro_input, punctuated::Punctuated,
};

struct Input {
    root: Path,
    stages: Punctuated<Expr, Token![,]>,
}

impl Parse for Input {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let root = input.parse()?;
        input.parse::<Token![;]>()?;
        let stages = Punctuated::<Expr, Token![,]>::parse_terminated(input)?;
        Ok(Self { root, stages })
    }
}

#[proc_macro]
pub fn static_evaluator(input: TokenStream) -> TokenStream {
    let Input { root, mut stages } = parse_macro_input!(input as Input);
    if stages.len() == 1 {
        let expr = strip_parens(stages.first().cloned().expect("one stage"));
        if let syn::Expr::Tuple(tuple) = expr {
            stages = tuple.elems;
        }
    }
    let count = stages.len();
    if count == 0 {
        return quote!(#root::__macro_support::from_static(())).into();
    }

    let stage_types: Vec<_> = (0..count)
        .map(|index| format_ident!("__Stage{index}", span = Span::mixed_site()))
        .collect();
    let stage_values: Vec<_> = (0..count)
        .map(|index| format_ident!("__stage{index}", span = Span::mixed_site()))
        .collect();
    let stage_exprs: Vec<_> = stages.into_iter().collect();
    let tuple_values = &stage_values;
    let arms = (0..count).map(|index| {
        let field = syn::Index::from(index);
        quote!(#index => (self.0.#field)(context),)
    });
    let generics = &stage_types;

    quote!({
        struct __ScoreSetStaticStages<#(#generics),*>( ( #(#generics,)* ) );
        impl<__Context, __Output, #(#generics),*> #root::__macro_support::StageStorage<__Context, __Output>
            for __ScoreSetStaticStages<#(#generics),*>
        where
            #(#generics: ::core::ops::Fn(&mut __Context) -> __Output,)*
        {
            #[inline]
            fn len(&self) -> ::core::primitive::usize { #count }
            #[inline]
            fn call_at(
                &self,
                index: ::core::primitive::usize,
                context: &mut __Context,
            ) -> __Output {
                match index {
                    #(#arms)*
                    _ => ::core::unreachable!("stage index checked by Evaluation"),
                }
            }
        }
        let (#(#stage_values,)*) = (#(#stage_exprs,)*);
        #root::__macro_support::from_static(__ScoreSetStaticStages((#(#tuple_values,)*)))
    }).into()
}

fn strip_parens(expr: Expr) -> Expr {
    match expr {
        Expr::Paren(paren) => strip_parens(*paren.expr),
        Expr::Group(group) => strip_parens(*group.expr),
        expr => expr,
    }
}
