<p align="center">
  <a href="https://whaleprep.oiupoyt.space"><img src="docs/images/banner.png" alt="WhalePrep. Practise real JEE Main questions, with the working. whaleprep.oiupoyt.space" width="100%"></a>
</p>

<h3 align="center"><a href="https://whaleprep.oiupoyt.space">Open WhalePrep</a></h3>

<p align="center">Free practice for JEE Main, JEE Advanced and NEET, on a phone or a computer. Try a question on the front page without signing in.</p>

## What it does

| | |
|---|---|
| **Practice** | Pick a chapter and answer. Each answer is marked at once, with the worked solution. |
| **Mistakes** | A question you get wrong comes back the next day, and once more three days after you get it right. |
| **Real papers** | Past papers by date and shift, marked by that year's rules, with one clock for the whole paper. |
| **Your own papers** | Choose the chapters, length, difficulty and years, then share the link. |
| **A sea map** | Each chapter is an island that grows as you get more right. |

## Run your own

You need Rust and a question bank. [docs/development.md](docs/development.md) covers setup, settings and tests.

```sh
WHALEPREP_TEST_LOGIN=1 cargo run
```

## More

- [DATA.md](DATA.md): where the questions and answers come from, and how they were checked
- [SECURITY.md](SECURITY.md): how accounts are protected, and how to report a problem
- [deploy/README.md](deploy/README.md): launch, update and rollback

## Credits

The questions come from [jee_mains_pyqs_data_base](https://github.com/HostServer001/jee_mains_pyqs_data_base) (MIT), and the JEE Advanced ones from [JEEBench](https://github.com/dair-iitd/jeebench) (MIT). NEET questions come from [dipikakhullar/neet](https://huggingface.co/datasets/dipikakhullar/neet) (MIT). Question figures: National Testing Agency, Government of India. WhalePrep is not connected with NTA. The fonts and KaTeX have their licences beside them in `static/`.
